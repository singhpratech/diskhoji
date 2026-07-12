//! What to do about a full disk: things that can probably go, big files nobody
//! has touched in a long time, and files that exist more than once.
//!
//! Nothing here deletes anything. It only points at nodes in the store; every
//! removal still goes through the ordinary, confirmed delete.

use crate::scan::{self, Store};
use rayon::prelude::*;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::Mutex;

const MIB: u64 = 1024 * 1024;
pub const OLD_DAYS: i64 = 365;
pub const OLD_MIN: u64 = 50 * MIB;
const LIST_CAP: usize = 300;

// ---------- clean up ----------

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Safety {
    /// the program that made it makes it again
    Rebuilds,
    /// may be wanted: look before deleting
    Review,
    /// already deleted once; emptied from the trash dialog
    Trash,
}

#[derive(Clone, Debug, Serialize)]
pub struct CleanGroup {
    pub key: &'static str,
    pub title: &'static str,
    pub note: &'static str,
    pub safety: Safety,
    pub bytes: u64,
    pub count: usize,
    /// largest first, capped
    pub ids: Vec<u32>,
}

#[derive(Clone, Default, Serialize)]
pub struct Insights {
    pub generation: u64,
    pub clean: Vec<CleanGroup>,
    pub clean_bytes: u64,
    pub old: Vec<u32>,
    pub old_bytes: u64,
    pub old_count: usize,
}

const GROUPS: [(&str, &str, &str, Safety); 7] = [
    ("build", "Build output", "Compilers and bundlers recreate these on the next build.", Safety::Rebuilds),
    ("deps", "Project dependencies", "A package install brings these back from the project's lock file.", Safety::Rebuilds),
    ("cache", "App and package caches", "Apps refill these as needed. Large downloads, such as AI models, would be fetched again.", Safety::Rebuilds),
    ("trash", "Trash", "Already deleted, still taking up space until you empty it.", Safety::Trash),
    ("installers", "Downloaded installers", "Installers and disk images in Downloads. Keep any you can't download again.", Safety::Review),
    ("temp", "Temporary and partial files", "Leftovers from interrupted downloads and crashed programs.", Safety::Review),
    ("logs", "Large logs", "Log files over 5 MiB. Check that nothing still needs the history.", Safety::Review),
];

fn has_child(s: &Store, id: u32, names: &[&str]) -> bool {
    let n = &s.nodes[id as usize];
    (n.first_child..n.first_child + n.child_count).any(|c| {
        let k = &s.nodes[c as usize];
        k.alive && names.iter().any(|x| s.name(c).eq_ignore_ascii_case(x))
    })
}

/// Which clean-up group a whole folder belongs to, if any.
fn classify_dir(s: &Store, id: u32) -> Option<usize> {
    let n = &s.nodes[id as usize];
    let name: &str = s.name(id);
    let parent = n.parent;
    let pname: &str = &s.name(parent);
    // the scan root's name is a full path; compare its last component
    let pname = pname.rsplit(['/', '\\']).next().unwrap_or(pname);
    let is = |a: &str| name.eq_ignore_ascii_case(a);
    let under = |a: &str| pname.eq_ignore_ascii_case(a);
    match name.as_bytes().first()? {
        b't' if name == "target" => has_child(s, id, &["CACHEDIR.TAG", ".rustc_info.json"]).then_some(0),
        b'n' if name == "node_modules" => {
            // a lock file beside it means a project, not an installed app
            has_child(s, parent, &["package-lock.json", "yarn.lock", "pnpm-lock.yaml", "bun.lockb", "bun.lock"]).then_some(1)
        }
        _ => {
            if is("__pycache__") || is(".pytest_cache") || is(".mypy_cache") || is(".ruff_cache") || is(".next")
                || is(".nuxt") || is(".turbo") || is(".parcel-cache") || is(".svelte-kit") || is("DerivedData")
            {
                return Some(0);
            }
            if (is("build") || name.starts_with("cmake-build-")) && has_child(s, id, &["CMakeCache.txt"]) {
                return Some(0);
            }
            if (is("Trash") && under("share")) || is(".Trash") || name.starts_with(".Trash-") || is("$Recycle.Bin") {
                return Some(3);
            }
            if under(".cache")
                || (under("Caches") && s.name(s.nodes[parent as usize].parent).ends_with("Library"))
                || (is("_cacache") && under(".npm"))
                || (is("caches") && under(".gradle"))
                || ((is("cache") || is("src")) && under("registry"))
                || is("Code Cache") || is("GPUCache") || is("CacheStorage") || is("Cache_Data")
                || (is("cache") && (under("pip") || under("mod") || under("yarn")))
            {
                return Some(2);
            }
            None
        }
    }
}

/// Per-extension group for loose files: 4 installers (Downloads only), 5 temp, 6 logs.
fn ext_group(ext: &str) -> Option<usize> {
    match ext {
        "iso" | "dmg" | "msi" | "exe" | "deb" | "rpm" | "appimage" | "pkg" | "img" => Some(4),
        "tmp" | "temp" | "crdownload" | "part" | "partial" | "swp" | "dmp" => Some(5),
        "log" => Some(6),
        _ => None,
    }
}

pub fn analyse(s: &Store, now: i64) -> Insights {
    let mut found: Vec<Vec<u32>> = vec![Vec::new(); GROUPS.len()];
    let mut old: Vec<u32> = Vec::new();
    let ext_groups: Vec<Option<usize>> = s.exts.iter().map(|e| ext_group(&e.name)).collect();
    // (node, inside Downloads). A matched folder is taken whole, so nothing
    // is ever counted twice.
    let mut stack: Vec<(u32, bool)> = vec![(0, false)];
    while let Some((id, dl)) = stack.pop() {
        let n = &s.nodes[id as usize];
        if !n.alive || n.size == 0 {
            continue;
        }
        if n.is_dir {
            if id != 0 && !scan::is_protected(s, id) {
                if let Some(g) = classify_dir(s, id) {
                    found[g].push(id);
                    continue;
                }
            }
            let dl = dl || s.name(id).rsplit(['/', '\\']).next().is_some_and(|x| x.eq_ignore_ascii_case("downloads"));
            stack.extend((n.first_child..n.first_child + n.child_count).map(|c| (c, dl)));
        } else {
            match ext_groups[n.ext as usize] {
                Some(4) if dl && n.size >= 20 * MIB => found[4].push(id),
                Some(5) if n.size >= MIB => found[5].push(id),
                Some(6) if n.size >= 5 * MIB => found[6].push(id),
                _ => {
                    if n.size >= OLD_MIN && n.mtime > 0 && now - n.mtime > OLD_DAYS * 86_400 {
                        old.push(id);
                    }
                }
            }
        }
    }
    let size = |id: &u32| s.nodes[*id as usize].size;
    let mut clean: Vec<CleanGroup> = Vec::new();
    for (g, mut ids) in found.into_iter().enumerate() {
        if ids.is_empty() {
            continue;
        }
        ids.sort_unstable_by_key(|i| std::cmp::Reverse(size(i)));
        let (key, title, note, safety) = GROUPS[g];
        let bytes = ids.iter().map(size).sum();
        let count = ids.len();
        ids.truncate(LIST_CAP);
        clean.push(CleanGroup { key, title, note, safety, bytes, count, ids });
    }
    clean.sort_by_key(|g| std::cmp::Reverse(g.bytes));
    old.sort_unstable_by_key(|i| std::cmp::Reverse(size(i)));
    let old_bytes = old.iter().map(size).sum();
    let old_count = old.len();
    old.truncate(LIST_CAP);
    Insights {
        generation: s.generation,
        clean_bytes: clean.iter().map(|g| g.bytes).sum(),
        clean,
        old,
        old_bytes,
        old_count,
    }
}

// ---------- duplicates ----------

#[derive(Clone, Debug, Serialize)]
pub struct DupeFile {
    pub id: u32,
    pub path: String,
    pub mtime: i64,
}

#[derive(Clone, Debug, Serialize)]
pub struct DupeGroup {
    /// size of one copy
    pub size: u64,
    /// oldest first: the first one is the suggested keeper
    pub files: Vec<DupeFile>,
}

impl DupeGroup {
    pub fn wasted(&self) -> u64 {
        self.size * (self.files.len() as u64).saturating_sub(1)
    }
}

pub const STAGE_IDLE: u8 = 0;
pub const STAGE_SIZES: u8 = 1;
pub const STAGE_READING: u8 = 2;
pub const STAGE_DONE: u8 = 3;

/// One duplicate search. Runs on its own thread; the UI polls it.
pub struct DupeJob {
    pub stage: AtomicU8,
    pub cancel: AtomicBool,
    pub done: AtomicU64,
    pub total: AtomicU64,
    pub generation: AtomicU64,
    pub groups: Mutex<Vec<DupeGroup>>,
    /// files that could not be read, so the result is honest about gaps
    pub unread: AtomicU64,
    /// bumped per run so a cancelled run can never publish over a newer one
    run: AtomicU64,
}

impl DupeJob {
    pub fn new() -> Self {
        DupeJob {
            stage: AtomicU8::new(STAGE_IDLE),
            cancel: AtomicBool::new(false),
            done: AtomicU64::new(0),
            total: AtomicU64::new(0),
            generation: AtomicU64::new(0),
            groups: Mutex::new(Vec::new()),
            unread: AtomicU64::new(0),
            run: AtomicU64::new(0),
        }
    }

    pub fn busy(&self) -> bool {
        matches!(self.stage.load(Ordering::SeqCst), STAGE_SIZES | STAGE_READING)
    }

    /// Reset for a new run, or None when one is already going.
    pub fn begin(&self, generation: u64) -> Option<u64> {
        let was = self.stage.swap(STAGE_SIZES, Ordering::SeqCst);
        if was == STAGE_SIZES || was == STAGE_READING {
            self.stage.store(was, Ordering::SeqCst);
            return None;
        }
        self.cancel.store(false, Ordering::SeqCst);
        self.done.store(0, Ordering::Relaxed);
        self.total.store(0, Ordering::Relaxed);
        self.unread.store(0, Ordering::Relaxed);
        self.generation.store(generation, Ordering::SeqCst);
        self.groups.lock().unwrap().clear();
        Some(self.run.fetch_add(1, Ordering::SeqCst) + 1)
    }

    /// Forget results that point into a store that no longer exists.
    pub fn invalidate(&self) {
        self.cancel.store(true, Ordering::SeqCst);
        if !self.busy() {
            self.groups.lock().unwrap().clear();
            self.stage.store(STAGE_IDLE, Ordering::SeqCst);
        }
    }
}

/// Live files big enough to be worth comparing.
pub fn dupe_candidates(s: &Store, min: u64) -> Vec<(u32, String)> {
    (0..s.nodes.len() as u32)
        .into_par_iter()
        .filter(|id| {
            let n = &s.nodes[*id as usize];
            n.alive && !n.is_dir && n.size >= min
        })
        .map(|id| (id, scan::path_of(s, id)))
        .collect()
}

struct Cand {
    id: u32,
    path: String,
    len: u64,
    mtime: i64,
}

const EDGE: u64 = 16 * 1024;

/// Hash the first and last 16 KiB: rules out nearly every same-size stranger
/// without reading whole files.
fn edge_hash(path: &str, len: u64) -> std::io::Result<[u8; 32]> {
    let mut f = std::fs::File::open(path)?;
    let mut h = blake3::Hasher::new();
    let mut buf = Vec::with_capacity(EDGE as usize);
    (&mut f).take(EDGE).read_to_end(&mut buf)?;
    h.update(&buf);
    if len > EDGE {
        buf.clear();
        f.seek(SeekFrom::Start(len.saturating_sub(EDGE)))?;
        f.take(EDGE).read_to_end(&mut buf)?;
        h.update(&buf);
    }
    Ok(*h.finalize().as_bytes())
}

fn full_hash(path: &str, job: &DupeJob) -> std::io::Result<Option<[u8; 32]>> {
    let mut f = std::fs::File::open(path)?;
    let mut h = blake3::Hasher::new();
    let mut buf = vec![0u8; MIB as usize];
    loop {
        if job.cancel.load(Ordering::Relaxed) {
            return Ok(None);
        }
        let n = f.read(&mut buf)?;
        if n == 0 {
            return Ok(Some(*h.finalize().as_bytes()));
        }
        h.update(&buf[..n]);
        job.done.fetch_add(n as u64, Ordering::Relaxed);
    }
}

/// Identity on disk, so two hardlinks to one file are not "duplicates".
#[cfg(unix)]
fn inode(md: &std::fs::Metadata) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    Some((md.dev(), md.ino()))
}
#[cfg(not(unix))]
fn inode(_md: &std::fs::Metadata) -> Option<(u64, u64)> {
    None // the scanner already counts extra hardlinks as 0 bytes
}

/// Same length, then same edges, then the same BLAKE3 of the whole content.
pub fn find_dupes(cands: Vec<(u32, String)>, job: &DupeJob, run: u64) {
    let finish = |groups: Vec<DupeGroup>, ok: bool| {
        if job.run.load(Ordering::SeqCst) == run {
            *job.groups.lock().unwrap() = groups;
            job.stage.store(if ok { STAGE_DONE } else { STAGE_IDLE }, Ordering::SeqCst);
        }
    };
    let cancelled = || job.cancel.load(Ordering::Relaxed);
    // a few readers keep an SSD busy without thrashing a spinning disk
    let Ok(pool) = rayon::ThreadPoolBuilder::new().num_threads(4).build() else {
        return finish(Vec::new(), false);
    };
    let stats: Vec<(Cand, Option<(u64, u64)>)> = cands
        .into_par_iter()
        .filter_map(|(id, path)| {
            let md = std::fs::symlink_metadata(&path).ok()?;
            if !md.is_file() || md.len() == 0 {
                return None;
            }
            let mtime = scan::mtime_of(&md);
            Some((Cand { id, path, len: md.len(), mtime }, inode(&md)))
        })
        .collect();
    let mut seen = HashSet::new();
    let mut by_len: HashMap<u64, Vec<Cand>> = HashMap::new();
    for (c, ino) in stats {
        if ino.is_none_or(|i| seen.insert(i)) {
            by_len.entry(c.len).or_default().push(c);
        }
    }
    let same_len: Vec<Cand> = by_len.into_values().filter(|v| v.len() > 1).flatten().collect();
    if cancelled() {
        return finish(Vec::new(), false);
    }
    let edges: Vec<(Cand, Option<[u8; 32]>)> = pool.install(|| {
        same_len
            .into_par_iter()
            .map(|c| {
                let h = if cancelled() { None } else { edge_hash(&c.path, c.len).ok() };
                if h.is_none() {
                    job.unread.fetch_add(1, Ordering::Relaxed);
                }
                (c, h)
            })
            .collect()
    });
    let mut by_edge: HashMap<(u64, [u8; 32]), Vec<Cand>> = HashMap::new();
    for (c, h) in edges {
        if let Some(h) = h {
            by_edge.entry((c.len, h)).or_default().push(c);
        }
    }
    let mut likely: Vec<Cand> = by_edge.into_values().filter(|v| v.len() > 1).flatten().collect();
    if cancelled() {
        return finish(Vec::new(), false);
    }
    likely.sort_unstable_by_key(|c| std::cmp::Reverse(c.len));
    job.total.store(likely.iter().map(|c| c.len).sum(), Ordering::Relaxed);
    job.stage.store(STAGE_READING, Ordering::SeqCst);
    let full: Vec<(Cand, Option<[u8; 32]>)> = pool.install(|| {
        likely
            .into_par_iter()
            .with_max_len(1)
            .map(|c| {
                let h = match full_hash(&c.path, job) {
                    Ok(h) => h,
                    Err(_) => {
                        job.unread.fetch_add(1, Ordering::Relaxed);
                        None
                    }
                };
                (c, h)
            })
            .collect()
    });
    if cancelled() {
        return finish(Vec::new(), false);
    }
    let mut by_hash: HashMap<(u64, [u8; 32]), Vec<Cand>> = HashMap::new();
    for (c, h) in full {
        if let Some(h) = h {
            by_hash.entry((c.len, h)).or_default().push(c);
        }
    }
    let mut groups: Vec<DupeGroup> = by_hash
        .into_iter()
        .filter(|(_, v)| v.len() > 1)
        .map(|((len, _), mut v)| {
            v.sort_by(|a, b| a.mtime.cmp(&b.mtime).then(a.path.len().cmp(&b.path.len())).then(a.path.cmp(&b.path)));
            DupeGroup {
                size: len,
                files: v.into_iter().map(|c| DupeFile { id: c.id, path: c.path, mtime: c.mtime }).collect(),
            }
        })
        .collect();
    groups.sort_by_key(|g| std::cmp::Reverse(g.wasted()));
    finish(groups, true);
}

/// Before the extra copies go, make sure the one being kept is still there,
/// unchanged since it was compared.
pub fn keeper_intact(path: &str, size: u64, mtime: i64) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.is_file() && m.len() == size && scan::mtime_of(&m) == mtime)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::{FlattenMeta, Progress, ScanOptions};
    use std::path::{Path, PathBuf};

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("diskhoji-test-{}-{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    fn put(root: &Path, rel: &str, byte: u8, len: usize) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, vec![byte; len]).unwrap();
    }
    fn store(root: &Path) -> Store {
        let r = scan::scan_root(root, &Progress::new(), &ScanOptions::default()).unwrap();
        scan::flatten(
            r.root,
            FlattenMeta {
                root_path: root.to_string_lossy().into(),
                elapsed_ms: 0,
                generation: 1,
                errors: 0,
                skipped: 0,
                multi: false,
                is_volume: false,
                volumes: r.volumes,
            },
        )
    }
    fn names(s: &Store, i: &Insights, key: &str) -> Vec<String> {
        i.clean
            .iter()
            .find(|g| g.key == key)
            .map(|g| g.ids.iter().map(|id| scan::path_of(s, *id)[s.root_path.len() + 1..].replace('\\', "/")).collect())
            .unwrap_or_default()
    }

    #[test]
    fn cleanup_finds_rebuildable_things_and_leaves_lookalikes() {
        let d = tmp("clean");
        put(&d, "app/target/CACHEDIR.TAG", 1, 10);
        put(&d, "app/target/debug/x.o", 1, 9000);
        put(&d, "archery/target/photo.jpg", 1, 9000); // just a folder called target
        put(&d, "web/package-lock.json", 1, 10);
        put(&d, "web/node_modules/a/index.js", 1, 9000);
        put(&d, "Editor/resources/node_modules/a/index.js", 1, 9000); // an installed app
        put(&d, ".cache/thing/blob", 1, 9000);
        put(&d, ".cache/thing/__pycache__/x.pyc", 1, 9000); // nested: not counted twice
        let s = store(&d);
        let i = analyse(&s, 2_000_000_000);
        assert_eq!(names(&s, &i, "build"), ["app/target"]);
        assert_eq!(names(&s, &i, "deps"), ["web/node_modules"]);
        assert_eq!(names(&s, &i, "cache"), [".cache/thing"]);
        assert!(i.clean_bytes <= s.nodes[0].size);
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn dupes_match_content_not_just_size() {
        let d = tmp("dupes");
        put(&d, "a/one.bin", 7, 200_000);
        put(&d, "b/two.bin", 7, 200_000);
        put(&d, "c/same-size.bin", 8, 200_000);
        // same length and same first and last 16 KiB, different middle
        let mut v = vec![7u8; 200_000];
        v[100_000] = 9;
        std::fs::write(d.join("c/sneaky.bin"), v).unwrap();
        #[cfg(unix)]
        std::fs::hard_link(d.join("a/one.bin"), d.join("a/link.bin")).unwrap();
        let s = store(&d);
        let job = DupeJob::new();
        let run = job.begin(1).unwrap();
        assert!(job.begin(1).is_none(), "one search at a time");
        find_dupes(dupe_candidates(&s, 1024), &job, run);
        let g = job.groups.lock().unwrap();
        assert_eq!(g.len(), 1);
        assert_eq!(g[0].files.len(), 2);
        assert_eq!(g[0].wasted(), 200_000);
        assert_eq!(job.stage.load(Ordering::SeqCst), STAGE_DONE);
        let k = &g[0].files[0];
        assert!(keeper_intact(&k.path, g[0].size, k.mtime));
        std::fs::remove_file(&k.path).unwrap();
        assert!(!keeper_intact(&k.path, g[0].size, k.mtime));
        drop(g);
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn folders_take_the_kind_that_fills_them() {
        let d = tmp("kinds");
        put(&d, "trip/a.mp4", 1, 90_000);
        put(&d, "trip/notes.txt", 1, 5_000);
        let s = store(&d);
        let trip = scan::find_by_path(&s, &d.join("trip").to_string_lossy()).unwrap();
        assert_eq!(s.slot(trip), 0);
        assert_eq!(s.slot(0), 0);
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn globs() {
        use scan::glob_match as g;
        assert!(g("*.ISO", "ubuntu.iso") && g("a?c*", "abcd") && g("*", ""));
        assert!(!g("*.iso", "iso") && !g("a?c", "ac"));
        assert!(!g(&"*a".repeat(30), &"a".repeat(29))); // finishes at once
    }
}
