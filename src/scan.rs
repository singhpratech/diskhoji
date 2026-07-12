use rayon::prelude::*;
use std::collections::{BinaryHeap, HashMap, HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;

use crate::DiskUse;

/// Directories have no extension; their `ext` holds `EXT_DIR_BASE + kind`, the
/// kind of file that fills most of the folder, so charts can colour a folder
/// by what is in it.
const EXT_DIR_BASE: u16 = 0xFF00;
/// Distinct extensions we track; anything past this lands in "no extension"
/// (a disk full of `core.12345` files can otherwise overflow the u16 id).
const EXT_MAX: usize = 0xFE00;

/// The eight kinds of file, in fixed colour order, plus "Other" (`KIND_OTHER`).
pub const KINDS: [&str; 8] =
    ["Video", "Pictures", "Audio", "Documents", "Archives", "Programs", "Code", "Data"];
pub const KIND_OTHER: u8 = 255;

pub fn kind_name(slot: u8) -> &'static str {
    KINDS.get(slot as usize).copied().unwrap_or("Other")
}

/// What kind of file an extension is. A kind keeps its colour in every scan.
pub fn kind_of(ext: &str) -> u8 {
    match ext {
        "mp4" | "mkv" | "mov" | "avi" | "webm" | "m4v" | "wmv" | "flv" | "mts" | "m2ts" | "mpg" | "mpeg" | "3gp" | "vob" | "ogv" => 0,
        "jpg" | "jpeg" | "png" | "gif" | "bmp" | "webp" | "heic" | "heif" | "avif" | "tif" | "tiff" | "svg" | "ico" | "raw" | "cr2"
        | "cr3" | "nef" | "arw" | "dng" | "psd" | "ai" | "xcf" | "sketch" | "fig" | "blend" | "exr" | "hdr" | "tga" | "icns" => 1,
        "mp3" | "flac" | "wav" | "aac" | "m4a" | "ogg" | "opus" | "wma" | "aiff" | "mid" | "midi" | "ape" | "alac" => 2,
        "pdf" | "doc" | "docx" | "odt" | "rtf" | "pages" | "xls" | "xlsx" | "ods" | "numbers" | "ppt" | "pptx" | "odp" | "key"
        | "txt" | "md" | "nfo" | "epub" | "mobi" | "azw3" | "djvu" | "tex" | "ttf" | "otf" | "woff" | "woff2" => 3,
        "zip" | "7z" | "rar" | "tar" | "gz" | "bz2" | "xz" | "zst" | "tgz" | "txz" | "lz4" | "lzma" | "br" | "cab" | "iso" | "img"
        | "dmg" | "vhd" | "vhdx" | "vmdk" | "qcow2" | "vdi" | "wim" | "bak" | "old" | "deb" | "rpm" | "appimage" | "flatpak"
        | "snap" | "msi" | "pkg" | "apk" | "aab" | "ipa" | "crate" | "whl" => 4,
        "exe" | "dll" | "sys" | "com" | "so" | "a" | "o" | "ko" | "lib" | "obj" | "pdb" | "app" | "dylib" | "rlib" | "rmeta"
        | "jar" | "class" | "dex" | "pyc" | "pyo" | "pyd" | "node" | "wasm" | "elf" | "bc" => 5,
        "js" | "jsx" | "ts" | "tsx" | "mjs" | "cjs" | "py" | "rs" | "c" | "h" | "cpp" | "hpp" | "cc" | "cxx" | "java" | "kt" | "go"
        | "rb" | "php" | "cs" | "swift" | "html" | "htm" | "css" | "scss" | "sass" | "less" | "vue" | "svelte" | "sh" | "bat"
        | "ps1" | "lua" | "pl" | "r" | "ipynb" | "json" | "xml" | "yaml" | "yml" | "toml" | "ini" | "cfg" | "conf" | "plist"
        | "map" | "lock" | "d" | "cmake" | "gradle" | "dart" | "scala" | "zig" | "asm" | "s" => 6,
        "sql" | "db" | "sqlite" | "sqlite3" | "mdb" | "accdb" | "mdf" | "ldf" | "ibd" | "bin" | "dat" | "data" | "pak" | "cache" | "idx" | "pack"
        | "csv" | "tsv" | "jsonl" | "ndjson" | "parquet" | "arrow" | "avro" | "orc" | "h5" | "hdf5" | "npy" | "npz" | "safetensors"
        | "gguf" | "ggml" | "ckpt" | "pt" | "pth" | "onnx" | "tflite" | "pkl" | "log" | "sav" | "vpk" | "wad" | "unitypackage"
        | "uasset" | "ldb" | "sst" | "wal" => 7,
        _ => KIND_OTHER,
    }
}

pub struct Progress {
    pub files: AtomicU64,
    pub dirs: AtomicU64,
    pub bytes: AtomicU64,
    pub errors: AtomicU64,
    pub skipped: AtomicU64,
    /// other disks found inside the scanned folder and left out of it
    pub other_disks: Mutex<Vec<String>>,
    pub err_paths: Mutex<Vec<String>>,
    pub scanning: AtomicBool,
    pub cancel: AtomicBool,
    pub current: Mutex<String>,
    /// bytes this scan should add up to (a whole volume's used space), so the
    /// UI can show real progress; 0 when a plain folder is scanned
    pub expected: AtomicU64,
}

impl Progress {
    pub fn new() -> Self {
        Progress {
            files: AtomicU64::new(0),
            dirs: AtomicU64::new(0),
            bytes: AtomicU64::new(0),
            errors: AtomicU64::new(0),
            skipped: AtomicU64::new(0),
            other_disks: Mutex::new(Vec::new()),
            err_paths: Mutex::new(Vec::new()),
            scanning: AtomicBool::new(false),
            cancel: AtomicBool::new(false),
            current: Mutex::new(String::new()),
            expected: AtomicU64::new(0),
        }
    }
    pub fn reset(&self) {
        self.files.store(0, Ordering::Relaxed);
        self.dirs.store(0, Ordering::Relaxed);
        self.bytes.store(0, Ordering::Relaxed);
        self.errors.store(0, Ordering::Relaxed);
        self.skipped.store(0, Ordering::Relaxed);
        self.other_disks.lock().map(|mut v| v.clear()).ok();
        self.err_paths.lock().map(|mut v| v.clear()).ok();
        self.cancel.store(false, Ordering::Relaxed);
        self.expected.store(0, Ordering::Relaxed);
        self.current.lock().unwrap().clear();
    }
}

/// User-chosen scan filters. Persisted as JSON in the config dir so the
/// native window and `--web` share one set.
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct ScanOptions {
    /// skip dot-files on Unix / FILE_ATTRIBUTE_HIDDEN entries on Windows
    #[serde(default)]
    pub skip_hidden: bool,
    /// name patterns to leave out: `node_modules`, `*.iso`, `Cache*` — matched
    /// against each entry's file name, `*` and `?` wildcards, case-insensitive
    #[serde(default)]
    pub excludes: Vec<String>,
}

impl ScanOptions {
    pub fn parse_excludes(text: &str) -> Vec<String> {
        text.split(|c: char| c == ',' || c == '\n' || c == ';')
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .collect()
    }
    pub fn is_active(&self) -> bool {
        self.skip_hidden || !self.excludes.is_empty()
    }
}

/// Case-insensitive glob with `*` (any run) and `?` (one char). Backtracks to
/// the last `*` only, so a pattern like `*a*a*a*b` cannot blow up.
pub fn glob_match(pat: &str, name: &str) -> bool {
    let p: Vec<char> = pat.chars().flat_map(|c| c.to_lowercase()).collect();
    let n: Vec<char> = name.chars().flat_map(|c| c.to_lowercase()).collect();
    let (mut i, mut j) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while j < n.len() {
        if i < p.len() && p[i] == '*' {
            star = Some((i, j));
            i += 1;
        } else if i < p.len() && (p[i] == '?' || p[i] == n[j]) {
            i += 1;
            j += 1;
        } else if let Some((si, sj)) = star {
            i = si + 1;
            j = sj + 1;
            star = Some((si, sj + 1));
        } else {
            return false;
        }
    }
    p[i..].iter().all(|c| *c == '*')
}

struct Filter<'a> {
    opts: &'a ScanOptions,
}

impl<'a> Filter<'a> {
    fn excluded(&self, name: &str, md: Option<&fs::Metadata>) -> bool {
        if self.opts.skip_hidden && is_hidden(name, md) {
            return true;
        }
        self.opts.excludes.iter().any(|p| glob_match(p, name))
    }
}

#[cfg(windows)]
fn is_hidden(name: &str, md: Option<&fs::Metadata>) -> bool {
    use std::os::windows::fs::MetadataExt;
    const HIDDEN: u32 = 0x2;
    md.map(|m| m.file_attributes() & HIDDEN != 0).unwrap_or(false) || name.starts_with('.')
}
#[cfg(not(windows))]
fn is_hidden(name: &str, _md: Option<&fs::Metadata>) -> bool {
    name.starts_with('.')
}

pub struct LocalNode {
    pub name: Box<str>,
    pub size: u64,
    /// what the folder's own listing takes on disk (0 for a file)
    pub own: u64,
    pub files: u32,
    pub is_dir: bool,
    /// last modification, seconds since the Unix epoch; for a directory the
    /// newest change anywhere inside it
    pub mtime: i64,
    /// directories anywhere inside (0 for a file)
    pub subdirs: u32,
    pub children: Vec<LocalNode>,
}

pub struct Node {
    /// where the name sits in `Store::names`: offset << 16 | length
    label: u64,
    pub size: u64,
    pub parent: u32,
    pub first_child: u32,
    pub child_count: u32,
    pub files: u32,
    pub ext: u16,
    pub is_dir: bool,
    pub alive: bool,
    pub mtime: i64,
    pub subdirs: u32,
}

pub struct ExtStat {
    pub name: String,
    pub bytes: u64,
    pub files: u64,
    pub slot: u8,
}

/// One mounted volume inside a scan (exactly one for a normal scan; one per
/// drive for "all volumes").
#[derive(Clone, serde::Serialize)]
pub struct VolInfo {
    pub path: String,
    pub total: u64,
    pub used: u64,
    pub free: u64,
    /// node id that holds this volume's tree (0 for a single-root scan)
    pub node: u32,
}

pub struct Store {
    pub nodes: Vec<Node>,
    /// every name back to back; millions of separate strings would cost
    /// more memory than everything else in the store
    names: Vec<u8>,
    pub exts: Vec<ExtStat>,
    pub root_path: String,
    pub elapsed_ms: u64,
    pub generation: u64,
    pub largest: Vec<u32>,
    pub dirs: u64,
    pub errors: u64,
    pub skipped: u64,
    /// true when the root is a synthetic "all volumes" node whose children
    /// are absolute mount paths
    pub multi: bool,
    pub volumes: Vec<VolInfo>,
    /// the scan root is itself a mount point, so disk used/free describe
    /// exactly this tree and free/unknown blocks make sense in the map
    pub is_volume: bool,
}

pub const ALL_VOLUMES: &str = "All volumes";

fn note_err(prog: &Progress, path: &Path) {
    prog.errors.fetch_add(1, Ordering::Relaxed);
    if let Ok(mut v) = prog.err_paths.lock() {
        if v.len() < 1000 {
            v.push(path.display().to_string());
        }
    }
}

#[cfg(unix)]
fn dev_of(md: &fs::Metadata) -> u64 {
    use std::os::unix::fs::MetadataExt;
    md.dev()
}
#[cfg(not(unix))]
fn dev_of(_md: &fs::Metadata) -> u64 {
    0
}

pub fn mtime_of(md: &fs::Metadata) -> i64 {
    md.modified()
        .ok()
        .and_then(|t| match t.duration_since(std::time::UNIX_EPOCH) {
            Ok(d) => Some(d.as_secs() as i64),
            Err(e) => Some(-(e.duration().as_secs() as i64)),
        })
        .unwrap_or(0)
}

/// Is `path` the top of its filesystem (a mount point / drive root)?
pub fn is_mount_point(path: &Path) -> bool {
    #[cfg(unix)]
    {
        let Ok(md) = fs::metadata(path) else { return false };
        match path.parent() {
            None => true,
            Some(p) => match fs::metadata(p) {
                Ok(pm) => dev_of(&pm) != dev_of(&md) || p == path,
                Err(_) => false,
            },
        }
    }
    #[cfg(windows)]
    {
        let s = path.to_string_lossy();
        let s = s.trim_end_matches(['\\', '/']);
        s.len() == 2 && s.ends_with(':')
    }
}
/// Hardlinked files share one copy of their bytes on disk; only the first
/// sighting of a (volume, file-id) pair gets counted, the rest count as 0.
/// Split into shards so worker threads rarely wait for each other.
struct SeenLinks([Mutex<HashSet<(u64, u128)>>; 64]);

impl SeenLinks {
    fn new() -> Self {
        SeenLinks(std::array::from_fn(|_| Mutex::new(HashSet::new())))
    }
    /// true if this is the first sighting of the key (count it)
    fn first(&self, key: (u64, u128)) -> bool {
        let shard = (key.1 ^ (key.1 >> 6)) as usize & 63;
        self.0[shard].lock().map(|mut s| s.insert(key)).unwrap_or(true)
    }
}

/// What is mounted where, so a scan knows a different disk from a folder that
/// merely reports another device number.
#[derive(Default)]
struct Mounts {
    at: HashMap<PathBuf, Mount>,
    /// (device source, filesystem) of the scan root
    root: (String, String),
}

#[derive(Clone, Default)]
struct Mount {
    source: String,
    fs: String,
    real: bool,
}

#[derive(Debug, PartialEq)]
enum Crossing {
    Enter,
    /// something mounted here; `true` when it is a real disk worth telling about
    Leave(bool),
}

/// Filesystems that hold a person's files (as opposed to /proc and friends).
#[cfg(unix)]
pub const DISK_FS: [&str; 17] = [
    "ext4", "ext3", "ext2", "btrfs", "xfs", "zfs", "f2fs", "jfs", "reiserfs", "vfat", "exfat", "ntfs", "ntfs3",
    "fuseblk", "bcachefs", "apfs", "hfs",
];

/// `/proc/mounts` writes spaces, tabs, newlines and backslashes in octal.
#[cfg(any(target_os = "linux", test))]
pub fn unescape_mount(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let oct = b.get(i + 1..i + 4).filter(|d| b[i] == b'\\' && d.iter().all(|c| (b'0'..=b'7').contains(c)));
        if let Some(d) = oct {
            out.push(d.iter().fold(0u32, |a, c| a * 8 + (c - b'0') as u32) as u8);
            i += 4;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(target_os = "linux")]
fn mount_table() -> Vec<(PathBuf, Mount)> {
    let text = fs::read("/proc/self/mounts").unwrap_or_default();
    String::from_utf8_lossy(&text)
        .lines()
        .filter_map(|l| {
            let mut it = l.split_whitespace();
            let (source, at, kind) = (it.next()?, it.next()?, it.next()?);
            let m = Mount { source: source.into(), fs: kind.into(), real: DISK_FS.contains(&kind) };
            Some((PathBuf::from(unescape_mount(at)), m))
        })
        .collect()
}

#[cfg(target_os = "macos")]
fn mount_table() -> Vec<(PathBuf, Mount)> {
    let text = |p: &[libc::c_char]| unsafe { std::ffi::CStr::from_ptr(p.as_ptr()) }.to_string_lossy().into_owned();
    let mut list: *mut libc::statfs = std::ptr::null_mut();
    let n = unsafe { libc::getmntinfo(&mut list, libc::MNT_NOWAIT) };
    if n <= 0 || list.is_null() {
        return Vec::new();
    }
    unsafe { std::slice::from_raw_parts(list, n as usize) }
        .iter()
        .map(|m| {
            let kind = text(&m.f_fstypename);
            let real = DISK_FS.contains(&kind.as_str());
            (PathBuf::from(text(&m.f_mntonname)), Mount { source: text(&m.f_mntfromname), fs: kind, real })
        })
        .collect()
}

/// Windows shows mounted folders as reparse points, which are never entered.
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn mount_table() -> Vec<(PathBuf, Mount)> {
    Vec::new()
}

impl Mounts {
    fn load(root: &Path) -> Self {
        Self::build(root, &fs::canonicalize(root).unwrap_or_else(|_| root.into()), mount_table())
    }

    /// `real` is `root` with links resolved; mounts are listed by real path but
    /// the walk sees paths under `root` as the person typed it.
    fn build(root: &Path, real: &Path, table: Vec<(PathBuf, Mount)>) -> Self {
        let mut at = HashMap::new();
        let mut home: Option<(usize, (String, String))> = None;
        for (p, m) in table {
            let depth = p.components().count();
            // a later mount on the same spot hides the earlier one
            if real.starts_with(&p) && home.as_ref().map_or(true, |h| depth >= h.0) {
                home = Some((depth, (m.source.clone(), m.fs.clone())));
            }
            if let Ok(rel) = p.strip_prefix(real) {
                if !rel.as_os_str().is_empty() {
                    at.insert(root.join(rel), m);
                }
            }
        }
        Mounts { at, root: home.map(|h| h.1).unwrap_or_default() }
    }

    /// Should the walk go into `path`? A Btrfs subvolume, or a folder macOS
    /// keeps on its data volume, has its own device number yet is part of the
    /// same disk; leaving those out would silently lose a person's files.
    /// `first_dev` says whether a device number is new to this scan.
    fn crossing(&self, path: &Path, dev: u64, parent_dev: u64, first_dev: impl Fn(u64) -> bool) -> Crossing {
        match self.at.get(path) {
            Some(m) if m.fs == "btrfs" && m.source == self.root.0 && dev != parent_dev => {
                if first_dev(dev) { Crossing::Enter } else { Crossing::Leave(false) }
            }
            Some(m) => Crossing::Leave(m.real),
            None if dev == parent_dev => Crossing::Enter,
            // no mount list to go by: a new device number is a mount
            None if self.root.1.is_empty() => Crossing::Leave(true),
            // snapshots share their bytes with the live files
            None if path.file_name().is_some_and(|n| n == ".snapshots") => Crossing::Leave(false),
            None => if first_dev(dev) { Crossing::Enter } else { Crossing::Leave(false) },
        }
    }
}

/// How many folders to read at once. Most of a big scan is spent waiting for
/// the disk, and an SSD answers many questions as fast as one: on 6.5 million
/// entries that don't fit in memory, 64 readers took about half the time of 20.
/// A spinning disk has one head to move, so it gets only a few.
fn readers(dev: u64) -> usize {
    if let Some(n) = std::env::var("DISKHOJI_READERS").ok().and_then(|n| n.parse().ok()) {
        return std::cmp::Ord::clamp(n, 1, 256);
    }
    if is_spinning(dev) {
        return 6;
    }
    let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
    if cfg!(target_os = "linux") { (cores * 4).clamp(16, 64) } else { (cores * 2).clamp(8, 32) }
}

#[cfg(target_os = "linux")]
fn is_spinning(dev: u64) -> bool {
    let base = format!("/sys/dev/block/{}:{}", libc::major(dev), libc::minor(dev));
    // a partition has no queue of its own; its disk is one level up
    ["queue/rotational", "../queue/rotational"]
        .iter()
        .find_map(|p| fs::read_to_string(format!("{base}/{p}")).ok())
        .is_some_and(|v| v.trim() == "1")
}
#[cfg(not(target_os = "linux"))]
fn is_spinning(_dev: u64) -> bool {
    false
}

/// Walk `path` on threads of its own, so waiting for the disk never holds up
/// the search and layout work that shares the general pool.
fn walk_tree(path: &Path, md: &fs::Metadata, prog: &Progress, opts: &ScanOptions, depth: u32) -> Option<LocalNode> {
    let walk = Walk::new(path, dev_of(md), prog, opts);
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(readers(dev_of(md)))
        .stack_size(8 << 20)
        .thread_name(|i| format!("scan-{i}"))
        .build();
    match pool {
        Ok(p) => p.install(|| scan_dir(path, md, &walk, depth)),
        // too many threads for this system: the general pool still works
        Err(_) => scan_dir(path, md, &walk, depth),
    }
}

/// Everything the workers share during one walk.
struct Walk<'a> {
    prog: &'a Progress,
    seen: SeenLinks,
    devs: Mutex<HashSet<u64>>,
    mounts: Mounts,
    filter: Filter<'a>,
}

impl<'a> Walk<'a> {
    fn new(root: &Path, dev: u64, prog: &'a Progress, opts: &'a ScanOptions) -> Self {
        Walk {
            prog,
            seen: SeenLinks::new(),
            devs: Mutex::new(HashSet::from([dev])),
            mounts: Mounts::load(root),
            filter: Filter { opts },
        }
    }
}

#[cfg(unix)]
fn dir_size_on_disk(md: &fs::Metadata) -> u64 {
    use std::os::unix::fs::MetadataExt;
    md.blocks().saturating_mul(512)
}
#[cfg(not(unix))]
fn dir_size_on_disk(_md: &fs::Metadata) -> u64 {
    0
}

/// Bytes a file actually occupies on disk — sparse, compressed, and cloud
/// placeholder files count what they really use, and every set of hardlinks
/// is counted once. This is what makes the totals agree with the drive's
/// used/free numbers instead of overshooting them.
#[cfg(unix)]
fn file_size_on_disk(_ent: &fs::DirEntry, md: &fs::Metadata, seen: &SeenLinks) -> u64 {
    use std::os::unix::fs::MetadataExt;
    if md.nlink() > 1 && !seen.first((md.dev(), md.ino() as u128)) {
        return 0;
    }
    md.blocks().saturating_mul(512)
}

#[cfg(windows)]
fn file_size_on_disk(ent: &fs::DirEntry, md: &fs::Metadata, seen: &SeenLinks) -> u64 {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{
        CloseHandle, GetLastError, SetLastError, INVALID_HANDLE_VALUE,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FileIdInfo, FileStandardInfo, GetCompressedFileSizeW,
        GetFileInformationByHandleEx, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
        FILE_ID_INFO, FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
        FILE_STANDARD_INFO, OPEN_EXISTING,
    };
    let path = ent.path();
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    unsafe {
        // Attribute-only opens bypass sharing locks, so even pagefile.sys opens.
        // OPEN_REPARSE_POINT keeps OneDrive placeholders dehydrated.
        let h = CreateFileW(
            wide.as_ptr(),
            FILE_READ_ATTRIBUTES,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
            std::ptr::null_mut(),
        );
        if h != INVALID_HANDLE_VALUE {
            let mut info: FILE_STANDARD_INFO = std::mem::zeroed();
            let ok = GetFileInformationByHandleEx(
                h,
                FileStandardInfo,
                &mut info as *mut _ as *mut core::ffi::c_void,
                std::mem::size_of::<FILE_STANDARD_INFO>() as u32,
            );
            if ok != 0 {
                let alloc = info.AllocationSize.max(0) as u64;
                if info.NumberOfLinks > 1 {
                    let mut id: FILE_ID_INFO = std::mem::zeroed();
                    let ok2 = GetFileInformationByHandleEx(
                        h,
                        FileIdInfo,
                        &mut id as *mut _ as *mut core::ffi::c_void,
                        std::mem::size_of::<FILE_ID_INFO>() as u32,
                    );
                    CloseHandle(h);
                    if ok2 != 0
                        && !seen.first((
                            id.VolumeSerialNumber,
                            u128::from_le_bytes(id.FileId.Identifier),
                        ))
                    {
                        return 0;
                    }
                    return alloc;
                }
                CloseHandle(h);
                return alloc;
            }
            CloseHandle(h);
        }
        // Couldn't open — GetCompressedFileSizeW works by path and still
        // reports compressed/sparse storage; last resort is the logical size.
        let mut hi: u32 = 0;
        SetLastError(0);
        let lo = GetCompressedFileSizeW(wide.as_ptr(), &mut hi);
        if lo != u32::MAX || GetLastError() == 0 {
            return (hi as u64) << 32 | lo as u64;
        }
    }
    md.len()
}

pub struct ScanResult {
    pub root: LocalNode,
    pub multi: bool,
    pub is_volume: bool,
    /// (mount path, disk usage) per volume, in child order for multi scans
    pub volumes: Vec<(String, DiskUse)>,
}

pub fn scan_root(path: &Path, prog: &Progress, opts: &ScanOptions) -> Option<ScanResult> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_dir() {
        return None;
    }
    let mut root = walk_tree(path, &meta, prog, opts, 0)?;
    root.name = path.to_string_lossy().into();
    let p = path.to_string_lossy().into_owned();
    let disk = crate::disk_usage(&p);
    Some(ScanResult {
        root,
        multi: false,
        is_volume: is_mount_point(path),
        volumes: vec![(p, disk)],
    })
}

/// Scan several mount points into one synthetic root ("All volumes"); each
/// child is one volume, named by its absolute mount path.
pub fn scan_all(
    roots: &[(String, DiskUse)],
    prog: &Progress,
    opts: &ScanOptions,
) -> Option<ScanResult> {
    let mut children = Vec::new();
    let mut vols = Vec::new();
    for (p, disk) in roots {
        if prog.cancel.load(Ordering::Relaxed) {
            return None;
        }
        let path = Path::new(p);
        let Ok(meta) = fs::metadata(path) else { continue };
        let mut n = walk_tree(path, &meta, prog, opts, 1)?;
        n.name = p.as_str().into();
        children.push(n);
        vols.push((p.clone(), *disk));
    }
    if children.is_empty() {
        return None;
    }
    let size = children.iter().map(|c| c.size).sum();
    let files = children.iter().map(|c| c.files).sum();
    let mtime = children.iter().map(|c| c.mtime).max().unwrap_or(0);
    let subdirs: u32 = children.iter().map(|c| 1 + c.subdirs).sum();
    // keep volumes in the order the user sees them (children sorted by size,
    // volumes follow so node ids line up after flatten)
    let mut order: Vec<usize> = (0..children.len()).collect();
    order.sort_by(|a, b| children[*b].size.cmp(&children[*a].size));
    let mut sorted_children = Vec::new();
    let mut sorted_vols = Vec::new();
    let mut children: Vec<Option<LocalNode>> = children.into_iter().map(Some).collect();
    for i in order {
        sorted_children.push(children[i].take().unwrap());
        sorted_vols.push(vols[i].clone());
    }
    Some(ScanResult {
        root: LocalNode {
            name: ALL_VOLUMES.into(),
            size,
            own: 0,
            files,
            is_dir: true,
            mtime,
            subdirs,
            children: sorted_children,
        },
        multi: true,
        is_volume: false,
        volumes: sorted_vols,
    })
}

/// One directory entry after looking at it.
enum Found {
    File(LocalNode),
    Dir(PathBuf, fs::Metadata),
    Nothing,
}

fn look(ent: &fs::DirEntry, dev: u64, walk: &Walk) -> Found {
    let prog = walk.prog;
    // DirEntry::metadata does not follow symlinks; a link counts as its own tiny size
    let md = match ent.metadata() {
        Ok(md) => md,
        // deleted since the folder was listed: not there to be counted
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Found::Nothing,
        // In a folder we may list but not look into. Its size is unknown, but
        // leaving it out altogether would hide that it exists.
        Err(_) => {
            note_err(prog, &ent.path());
            let is_dir = ent.file_type().is_ok_and(|t| t.is_dir());
            return Found::File(LocalNode {
                name: ent.file_name().to_string_lossy().into(),
                size: 0,
                own: 0,
                files: !is_dir as u32,
                is_dir,
                mtime: 0,
                subdirs: 0,
                children: Vec::new(),
            });
        }
    };
    let name = ent.file_name();
    let name = name.to_string_lossy();
    if walk.filter.opts.is_active() && walk.filter.excluded(&name, Some(&md)) {
        prog.skipped.fetch_add(1, Ordering::Relaxed);
        return Found::Nothing;
    }
    if md.is_dir() {
        let path = ent.path();
        let first = |d| walk.devs.lock().map(|mut s| s.insert(d)).unwrap_or(false);
        match walk.mounts.crossing(&path, dev_of(&md), dev, first) {
            Crossing::Enter => return Found::Dir(path, md),
            Crossing::Leave(true) => {
                if let Ok(mut v) = prog.other_disks.lock() {
                    v.push(path.to_string_lossy().into_owned());
                }
            }
            Crossing::Leave(false) => {}
        }
        return Found::Nothing;
    }
    Found::File(LocalNode {
        name: name.into(),
        size: file_size_on_disk(ent, &md, &walk.seen),
        own: 0,
        files: 1,
        is_dir: false,
        mtime: mtime_of(&md),
        subdirs: 0,
        children: Vec::new(),
    })
}

/// Folders with more entries than this are looked at by several threads.
const SPLIT: usize = 512;

fn scan_dir(path: &Path, md: &fs::Metadata, walk: &Walk, depth: u32) -> Option<LocalNode> {
    let prog = walk.prog;
    if prog.cancel.load(Ordering::Relaxed) {
        return None;
    }
    let dcount = prog.dirs.fetch_add(1, Ordering::Relaxed);
    if depth <= 4 || dcount % 512 == 0 {
        if let Ok(mut cur) = prog.current.try_lock() {
            *cur = path.to_string_lossy().into_owned();
        }
    }
    let dev = dev_of(md);
    let own = dir_size_on_disk(md);
    let mut node = LocalNode {
        name: path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into(),
        size: own,
        own,
        files: 0,
        is_dir: true,
        mtime: mtime_of(md),
        subdirs: 0,
        children: Vec::new(),
    };

    let mut entries: Vec<fs::DirEntry> = Vec::new();
    match fs::read_dir(path) {
        Ok(rd) => {
            for ent in rd {
                match ent {
                    Ok(e) => entries.push(e),
                    Err(_) => {
                        note_err(prog, path);
                        break;
                    }
                }
            }
        }
        Err(e) => {
            if e.kind() != std::io::ErrorKind::NotFound {
                note_err(prog, path);
            }
            return Some(node);
        }
    }

    // Counters are shared by every thread, so add to them once per batch.
    let batch = |ents: &[fs::DirEntry]| {
        let mut files = Vec::with_capacity(ents.len());
        let mut dirs = Vec::new();
        let (mut bytes, mut count) = (0, 0);
        for e in ents {
            match look(e, dev, walk) {
                Found::File(f) => {
                    bytes += f.size;
                    count += f.files as u64;
                    files.push(f);
                }
                Found::Dir(p, m) => dirs.push((p, m)),
                Found::Nothing => {}
            }
        }
        prog.files.fetch_add(count, Ordering::Relaxed);
        prog.bytes.fetch_add(bytes, Ordering::Relaxed);
        (files, dirs)
    };
    let (mut children, dirs) = if entries.len() > SPLIT {
        let parts: Vec<_> = entries.par_chunks(SPLIT / 2).map(batch).collect();
        parts.into_iter().fold((Vec::new(), Vec::new()), |mut a, p| {
            a.0.extend(p.0);
            a.1.extend(p.1);
            a
        })
    } else {
        batch(&entries)
    };
    drop(entries);
    prog.bytes.fetch_add(own, Ordering::Relaxed);

    let scanned: Vec<LocalNode> =
        dirs.into_par_iter().filter_map(|(p, m)| scan_dir(&p, &m, walk, depth + 1)).collect();
    children.extend(scanned);
    if prog.cancel.load(Ordering::Relaxed) {
        return None;
    }

    for c in &children {
        node.size += c.size;
        node.files += c.files;
        node.mtime = node.mtime.max(c.mtime);
        if c.is_dir {
            node.subdirs += 1 + c.subdirs;
        }
    }
    children.sort_unstable_by(|a, b| b.size.cmp(&a.size));
    children.shrink_to_fit();
    node.children = children;
    Some(node)
}

fn ext_of(name: &str) -> &str {
    match name.rfind('.') {
        Some(pos) if pos > 0 && pos + 1 < name.len() => {
            let ext = &name[pos + 1..];
            if ext.len() <= 12 && !ext.contains(char::is_whitespace) {
                ext
            } else {
                ""
            }
        }
        _ => "",
    }
}

pub struct FlattenMeta {
    pub root_path: String,
    pub elapsed_ms: u64,
    pub generation: u64,
    pub errors: u64,
    pub skipped: u64,
    pub multi: bool,
    pub is_volume: bool,
    pub volumes: Vec<(String, DiskUse)>,
}

pub fn flatten(root: LocalNode, meta: FlattenMeta) -> Store {
    let total_dirs = count_dirs(&root);
    // sized exactly: growing by doubling would leave up to half of it unused
    let mut nodes: Vec<Node> = Vec::with_capacity(root.files as usize + total_dirs as usize);
    let mut names: Vec<u8> = Vec::with_capacity(name_bytes(&root));
    let mut intern = |s: &str| {
        // no real name comes near this; cut on a character boundary regardless
        let mut len = s.len().min(u16::MAX as usize);
        while !s.is_char_boundary(len) {
            len -= 1;
        }
        let at = names.len() as u64;
        names.extend_from_slice(&s.as_bytes()[..len]);
        at << 16 | len as u64
    };
    let mut ext_map: HashMap<String, u16> = HashMap::new();
    let mut exts: Vec<ExtStat> = Vec::new();
    // always present, so the overflow bucket exists
    exts.push(ExtStat { name: String::new(), bytes: 0, files: 0, slot: KIND_OTHER });
    ext_map.insert(String::new(), 0);
    // min-heap of (size, id) keeping the N largest files
    let mut heap: BinaryHeap<std::cmp::Reverse<(u64, u32)>> = BinaryHeap::new();
    const TOP_N: usize = 200;

    nodes.push(Node {
        label: intern(&root.name),
        size: root.size,
        parent: 0,
        first_child: 0,
        child_count: 0,
        files: root.files,
        ext: EXT_DIR_BASE,
        is_dir: true,
        alive: true,
        mtime: root.mtime,
        subdirs: root.subdirs,
    });

    let mut queue: VecDeque<(u32, Vec<LocalNode>)> = VecDeque::new();
    queue.push_back((0, root.children));

    while let Some((pid, children)) = queue.pop_front() {
        let first = nodes.len() as u32;
        nodes[pid as usize].first_child = first;
        nodes[pid as usize].child_count = children.len() as u32;
        let mut pending: Vec<(u32, Vec<LocalNode>)> = Vec::new();
        for c in children {
            let id = nodes.len() as u32;
            let ext = if c.is_dir {
                EXT_DIR_BASE
            } else {
                let mut e = ext_of(&c.name).to_ascii_lowercase();
                if exts.len() >= EXT_MAX && !ext_map.contains_key(&e) {
                    e = String::new();
                }
                let next = exts.len() as u16;
                let eid = *ext_map.entry(e.clone()).or_insert_with(|| {
                    let slot = kind_of(&e);
                    exts.push(ExtStat { name: e, bytes: 0, files: 0, slot });
                    next
                });
                exts[eid as usize].bytes += c.size;
                exts[eid as usize].files += 1;
                eid
            };
            if !c.is_dir {
                if heap.len() < TOP_N {
                    heap.push(std::cmp::Reverse((c.size, id)));
                } else if let Some(&std::cmp::Reverse((min_sz, _))) = heap.peek() {
                    if c.size > min_sz {
                        heap.pop();
                        heap.push(std::cmp::Reverse((c.size, id)));
                    }
                }
            }
            nodes.push(Node {
                label: intern(&c.name),
                size: c.size,
                parent: pid,
                first_child: 0,
                child_count: 0,
                files: c.files,
                ext,
                is_dir: c.is_dir,
                alive: true,
                mtime: c.mtime,
                subdirs: c.subdirs,
            });
            if !c.children.is_empty() {
                pending.push((id, c.children));
            }
        }
        for p in pending {
            queue.push_back(p);
        }
    }

    colour_folders(&mut nodes, &exts);

    // into_sorted_vec on Reverse<_> already yields largest-first
    let largest: Vec<u32> = heap.into_sorted_vec().into_iter().map(|r| r.0 .1).collect();

    // volume → node id: single scan = root; multi = the depth-1 child whose
    // name is the mount path
    let volumes = meta
        .volumes
        .iter()
        .map(|(p, disk)| {
            let node = if meta.multi {
                let r = &nodes[0];
                (r.first_child..r.first_child + r.child_count)
                    .find(|c| name_in(&names, &nodes[*c as usize]) == p.as_str())
                    .unwrap_or(0)
            } else {
                0
            };
            VolInfo { path: p.clone(), total: disk.total, used: disk.used, free: disk.free, node }
        })
        .collect();

    Store {
        nodes,
        names,
        exts,
        root_path: meta.root_path,
        elapsed_ms: meta.elapsed_ms,
        generation: meta.generation,
        largest,
        dirs: total_dirs,
        errors: meta.errors,
        skipped: meta.skipped,
        multi: meta.multi,
        volumes,
        is_volume: meta.is_volume,
    }
}

/// Give every folder the kind that fills most of it. Children always have a
/// higher id than their parent, so one reverse pass rolls the totals up.
fn colour_folders(nodes: &mut [Node], exts: &[ExtStat]) {
    let mut ix = vec![0u32; nodes.len()];
    let mut n_dirs = 0u32;
    for (i, n) in nodes.iter().enumerate() {
        if n.is_dir {
            ix[i] = n_dirs;
            n_dirs += 1;
        }
    }
    let mut sums = vec![[0f32; 9]; n_dirs as usize];
    for i in (0..nodes.len()).rev() {
        let parent = ix[nodes[i].parent as usize] as usize;
        if nodes[i].is_dir {
            let own = sums[ix[i] as usize];
            let (best, _) = own
                .iter()
                .enumerate()
                .fold((8, 0.0), |b, (k, v)| if *v > b.1 { (k, *v) } else { b });
            nodes[i].ext = EXT_DIR_BASE + if best < 8 { best as u16 } else { KIND_OTHER as u16 };
            if i != 0 {
                for k in 0..9 {
                    sums[parent][k] += own[k];
                }
            }
        } else {
            let k = exts[nodes[i].ext as usize].slot.min(8) as usize;
            sums[parent][k] += nodes[i].size as f32;
        }
    }
}

fn name_in<'a>(names: &'a [u8], n: &Node) -> &'a str {
    let (at, len) = ((n.label >> 16) as usize, (n.label & 0xffff) as usize);
    std::str::from_utf8(&names[at..at + len]).unwrap_or("\u{fffd}")
}

fn name_bytes(n: &LocalNode) -> usize {
    n.name.len() + n.children.iter().map(name_bytes).sum::<usize>()
}

impl Store {
    pub fn name(&self, id: u32) -> &str {
        name_in(&self.names, &self.nodes[id as usize])
    }

    /// Colour slot of a node: a file's kind, or the kind that fills a folder.
    pub fn slot(&self, id: u32) -> u8 {
        let n = &self.nodes[id as usize];
        if n.is_dir {
            (n.ext - EXT_DIR_BASE) as u8
        } else {
            self.exts[n.ext as usize].slot
        }
    }

    /// (bytes, files) per kind, `KINDS` order with "Other" last.
    pub fn kind_totals(&self) -> [(u64, u64); 9] {
        let mut out = [(0, 0); 9];
        for e in &self.exts {
            let k = e.slot.min(8) as usize;
            out[k].0 += e.bytes;
            out[k].1 += e.files;
        }
        out
    }
}

fn count_dirs(n: &LocalNode) -> u64 {
    1 + n.children.iter().filter(|c| c.is_dir).map(count_dirs).sum::<u64>()
}

/// The volume a node belongs to, if the node IS a volume root (so used/free
/// blocks can be drawn around its tree).
pub fn volume_of(store: &Store, id: u32) -> Option<&VolInfo> {
    if store.multi {
        store.volumes.iter().find(|v| v.node == id && id != 0)
    } else if id == 0 && store.is_volume {
        store.volumes.first()
    } else {
        None
    }
}

pub fn path_of(store: &Store, id: u32) -> String {
    const SEP: char = std::path::MAIN_SEPARATOR;
    let mut parts: Vec<&str> = Vec::new();
    let mut cur = id;
    while cur != 0 {
        parts.push(&store.name(cur));
        cur = store.nodes[cur as usize].parent;
    }
    parts.reverse();
    if store.multi {
        // depth-1 names are absolute mount paths
        let Some(first) = parts.first() else { return store.root_path.clone() };
        let mut path = first.to_string();
        if path.ends_with(SEP) {
            path.pop();
        }
        for p in &parts[1..] {
            path.push(SEP);
            path.push_str(p);
        }
        if path.is_empty() {
            path.push(SEP);
        }
        return path;
    }
    let mut path = store.root_path.clone();
    if path.ends_with(SEP) {
        path.pop();
    }
    for p in parts.iter() {
        path.push(SEP);
        path.push_str(p);
    }
    if path.is_empty() {
        path.push(SEP);
    }
    path
}

pub fn ancestors_of(store: &Store, id: u32) -> Vec<u32> {
    let mut anc = Vec::new();
    let mut cur = id;
    while cur != 0 {
        cur = store.nodes[cur as usize].parent;
        anc.push(cur);
    }
    anc.reverse();
    anc
}

/// Things that must never be deleted through the model: the scan root, and
/// in an all-volumes scan the volume roots themselves.
pub fn is_protected(store: &Store, id: u32) -> bool {
    id == 0 || (store.multi && store.nodes[id as usize].parent == 0)
}

/// Mark a subtree dead and subtract its weight from ancestors and extension stats.
/// Returns (bytes_freed, files_removed).
pub fn remove_subtree(store: &mut Store, id: u32) -> (u64, u64) {
    let freed = store.nodes[id as usize].size;
    let files = store.nodes[id as usize].files as u64;
    let gone_dirs = {
        let n = &store.nodes[id as usize];
        if n.is_dir { n.subdirs + 1 } else { 0 }
    };

    let mut stack = vec![id];
    while let Some(n) = stack.pop() {
        let (first, count, ext, is_dir, size, alive) = {
            let nd = &store.nodes[n as usize];
            (nd.first_child, nd.child_count, nd.ext, nd.is_dir, nd.size, nd.alive)
        };
        if !alive {
            continue;
        }
        store.nodes[n as usize].alive = false;
        if is_dir {
            store.dirs = store.dirs.saturating_sub(1);
            for c in first..first + count {
                stack.push(c);
            }
        } else {
            let e = &mut store.exts[ext as usize];
            e.bytes = e.bytes.saturating_sub(size);
            e.files = e.files.saturating_sub(1);
        }
    }

    let mut cur = id;
    while cur != 0 {
        cur = store.nodes[cur as usize].parent;
        let nd = &mut store.nodes[cur as usize];
        nd.size = nd.size.saturating_sub(freed);
        nd.files = nd.files.saturating_sub(files as u32);
        nd.subdirs = nd.subdirs.saturating_sub(gone_dirs);
    }
    (freed, files)
}

/// Rebuild the live part of a store as a LocalNode tree (dead nodes dropped).
fn to_local(store: &Store, id: u32) -> LocalNode {
    let n = &store.nodes[id as usize];
    let children: Vec<LocalNode> = (n.first_child..n.first_child + n.child_count)
        .filter(|c| store.nodes[*c as usize].alive)
        .map(|c| to_local(store, c))
        .collect();
    let inside: u64 = children.iter().map(|c| c.size).sum();
    LocalNode {
        name: store.name(id).into(),
        size: n.size,
        own: if n.is_dir { n.size.saturating_sub(inside) } else { 0 },
        files: n.files,
        is_dir: n.is_dir,
        mtime: n.mtime,
        subdirs: n.subdirs,
        children,
    }
}

/// Replace one directory's subtree with a fresh scan of it and re-flatten, so
/// only that folder is rescanned. Returns the new store and the id of the
/// refreshed node in it.
pub fn replace_subtree(
    store: &Store,
    id: u32,
    mut fresh: LocalNode,
    generation: u64,
    elapsed_ms: u64,
    errors: u64,
    skipped: u64,
) -> (Store, u32) {
    let anc = ancestors_of(store, id);
    // path of names from root to target, used to find it again after flatten
    let mut trail: Vec<String> = anc
        .iter()
        .skip(1)
        .map(|a| store.name(*a).to_string())
        .collect();
    if id != 0 {
        trail.push(store.name(id).to_string());
    }
    fresh.name = store.name(id).into();
    let mut root = if trail.is_empty() {
        fresh
    } else {
        let mut root = to_local(store, 0);
        // walk down the trail and swap in the fresh subtree
        let mut cur = &mut root;
        for (i, name) in trail.iter().enumerate() {
            let pos = cur.children.iter().position(|c| *c.name == **name);
            let Some(pos) = pos else { break };
            if i + 1 == trail.len() {
                cur.children[pos] = fresh;
                break;
            }
            cur = &mut cur.children[pos];
        }
        root
    };
    fix_totals(&mut root);
    let volumes: Vec<(String, DiskUse)> = store
        .volumes
        .iter()
        .map(|v| (v.path.clone(), crate::disk_usage(&v.path)))
        .collect();
    let new = flatten(
        root,
        FlattenMeta {
            root_path: store.root_path.clone(),
            elapsed_ms,
            generation,
            errors,
            skipped,
            multi: store.multi,
            is_volume: store.is_volume,
            volumes,
        },
    );
    // locate the refreshed node by name trail
    let mut nid = 0u32;
    for name in &trail {
        let n = &new.nodes[nid as usize];
        let found = (n.first_child..n.first_child + n.child_count)
            .find(|c| new.name(*c) == name.as_str());
        match found {
            Some(c) => nid = c,
            None => break,
        }
    }
    (new, nid)
}

fn fix_totals(n: &mut LocalNode) -> (u64, u32, i64, u32) {
    if !n.is_dir {
        return (n.size, n.files, n.mtime, 0);
    }
    let mut size = n.own;
    let mut files = 0;
    let mut mt = n.mtime;
    let mut sd = 0;
    for c in n.children.iter_mut() {
        let (s, f, m, d) = fix_totals(c);
        size += s;
        files += f;
        mt = mt.max(m);
        if c.is_dir {
            sd += 1 + d;
        }
    }
    n.children.sort_unstable_by(|a, b| b.size.cmp(&a.size));
    n.size = size;
    n.files = files;
    n.mtime = mt;
    n.subdirs = sd;
    (size, files, mt, sd)
}

/// Resolve an absolute path back to a live node id (deepest match).
pub fn find_by_path(store: &Store, path: &str) -> Option<u32> {
    const SEP: char = std::path::MAIN_SEPARATOR;
    let path = path.trim_end_matches(SEP);
    let mut best = None;
    let mut stack = vec![0u32];
    while let Some(id) = stack.pop() {
        let p = path_of(store, id);
        let p = p.trim_end_matches(SEP);
        if p == path {
            return Some(id);
        }
        let is_prefix = path.starts_with(p)
            && (p.is_empty() || path[p.len()..].starts_with(SEP) || (store.multi && id == 0));
        if !is_prefix {
            continue;
        }
        best = Some(id);
        let n = &store.nodes[id as usize];
        for c in n.first_child..n.first_child + n.child_count {
            let k = &store.nodes[c as usize];
            if !k.alive {
                continue;
            }
            if k.is_dir {
                stack.push(c);
            } else if path_of(store, c) == path {
                return Some(c);
            }
        }
    }
    best
}

/// Case-insensitive name search (substring, or a glob when the query has `*`
/// or `?`) over live items under `under`; largest first, capped at `limit`.
/// Runs on every core, so typing stays fluid with millions of files.
pub fn search(store: &Store, under: u32, query: &str, limit: usize) -> Vec<u32> {
    let q = query.to_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    let glob = q.contains('*') || q.contains('?');
    let nodes = &store.nodes;
    let mut hits: Vec<u32> = (1..nodes.len() as u32)
        .into_par_iter()
        .filter(|id| {
            let n = &nodes[*id as usize];
            if !n.alive || *id == under {
                return false;
            }
            let name = store.name(*id);
            let m = if glob {
                glob_match(&q, name)
            } else if q.is_ascii() && name.is_ascii() {
                name.len() >= q.len()
                    && name.as_bytes().windows(q.len()).any(|w| w.eq_ignore_ascii_case(q.as_bytes()))
            } else {
                name.to_lowercase().contains(&q)
            };
            m && (under == 0 || is_under(store, *id, under))
        })
        .collect();
    let by_size = |a: &u32, b: &u32| nodes[*b as usize].size.cmp(&nodes[*a as usize].size).then(a.cmp(b));
    if hits.len() > limit {
        hits.select_nth_unstable_by(limit, by_size);
        hits.truncate(limit);
    }
    hits.sort_unstable_by(by_size);
    hits
}

fn is_under(store: &Store, id: u32, under: u32) -> bool {
    let mut cur = id;
    // ids only shrink on the way up
    while cur > under {
        cur = store.nodes[cur as usize].parent;
    }
    cur == under
}

fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

pub fn fmt_date(secs: i64) -> String {
    if secs <= 0 {
        return String::new();
    }
    // civil-from-days (Howard Hinnant), UTC
    let days = secs.div_euclid(86400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{:04}-{:02}-{:02}", y, m, d)
}

/// Write the live tree under `under` as CSV (path, kind, size on disk,
/// files, modified) into `out`, depth-first.
pub fn export_csv<W: std::io::Write>(store: &Store, under: u32, out: &mut W) -> std::io::Result<u64> {
    writeln!(out, "path,type,bytes,files,modified")?;
    let mut rows = 0u64;
    let mut stack = vec![under];
    while let Some(id) = stack.pop() {
        let n = &store.nodes[id as usize];
        if !n.alive {
            continue;
        }
        writeln!(
            out,
            "{},{},{},{},{}",
            csv_field(&path_of(store, id)),
            if n.is_dir { "folder" } else { "file" },
            n.size,
            n.files,
            fmt_date(n.mtime)
        )?;
        rows += 1;
        if n.is_dir {
            // push in reverse so the largest child is written first
            for c in (n.first_child..n.first_child + n.child_count).rev() {
                stack.push(c);
            }
        }
    }
    Ok(rows)
}

/// Human description for common extensions in plain words.
pub fn ext_description(ext: &str) -> &'static str {
    match ext {
        "" => "no extension",
        "jpg" | "jpeg" | "png" | "gif" | "bmp" | "webp" | "heic" | "tif" | "tiff" | "svg" | "ico" | "raw" | "cr2" | "nef" | "dng" => "image",
        "mp4" | "mkv" | "mov" | "avi" | "webm" | "m4v" | "wmv" | "flv" | "mts" => "video",
        "mp3" | "flac" | "wav" | "aac" | "m4a" | "ogg" | "opus" | "wma" | "aiff" => "audio",
        "pdf" => "PDF document",
        "doc" | "docx" | "odt" | "rtf" | "pages" => "document",
        "xls" | "xlsx" | "ods" | "csv" | "numbers" => "spreadsheet",
        "ppt" | "pptx" | "odp" | "key" => "presentation",
        "txt" | "md" | "log" | "nfo" => "text",
        "zip" | "7z" | "rar" | "tar" | "gz" | "bz2" | "xz" | "zst" | "tgz" | "lz4" => "archive",
        "iso" | "img" | "dmg" | "vhd" | "vhdx" | "vmdk" | "qcow2" | "vdi" => "disk image",
        "exe" | "msi" | "dll" | "sys" | "com" => "Windows program",
        "so" | "a" | "o" | "ko" => "shared library / object",
        "app" | "dylib" | "pkg" => "macOS program",
        "deb" | "rpm" | "appimage" | "flatpak" | "snap" => "Linux package",
        "apk" | "ipa" => "mobile app",
        "js" | "jsx" | "ts" | "tsx" | "mjs" | "cjs" => "JavaScript / TypeScript",
        "py" | "pyc" | "pyo" => "Python",
        "rs" | "rlib" | "rmeta" => "Rust",
        "c" | "h" | "cpp" | "hpp" | "cc" | "cxx" => "C / C++",
        "java" | "class" | "jar" | "kt" => "Java / Kotlin",
        "go" => "Go",
        "rb" => "Ruby",
        "php" => "PHP",
        "cs" => "C#",
        "swift" => "Swift",
        "html" | "htm" | "css" | "scss" => "web page",
        "json" | "xml" | "yaml" | "yml" | "toml" | "ini" | "cfg" | "conf" | "plist" => "config / data",
        "sql" | "db" | "sqlite" | "sqlite3" | "mdb" | "accdb" => "database",
        "bin" | "dat" | "pak" | "cache" | "idx" | "pack" => "binary data",
        "bak" | "old" | "tmp" | "temp" | "swp" | "part" | "crdownload" => "backup / temporary",
        "ttf" | "otf" | "woff" | "woff2" => "font",
        "epub" | "mobi" | "azw3" => "e-book",
        "psd" | "ai" | "xcf" | "sketch" | "fig" | "blend" => "design file",
        "torrent" => "torrent",
        "lnk" | "url" | "desktop" => "shortcut",
        "sav" | "vpk" | "wad" | "unitypackage" => "game data",
        "lock" => "lock file",
        "map" => "source map",
        "wasm" => "WebAssembly",
        "node" => "Node.js addon",
        "jsonl" | "parquet" | "arrow" | "h5" | "hdf5" | "npy" | "npz" | "safetensors" | "gguf" | "ckpt" | "pt" | "pth" | "onnx" => "dataset / model",
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mount(source: &str, fs: &str) -> Mount {
        Mount { source: source.into(), fs: fs.into(), real: DISK_FS.contains(&fs) }
    }

    #[test]
    fn mount_names_are_unescaped() {
        assert_eq!(unescape_mount("/media/My\\040Disk\\134x"), "/media/My Disk\\x");
        assert_eq!(unescape_mount("/a\\09"), "/a\\09");
        assert_eq!(unescape_mount("/end\\04"), "/end\\04");
    }

    /// Fedora-style Btrfs: /home is a subvolume of the same disk and has to be
    /// counted; the same subvolume mounted twice must not be counted twice.
    #[test]
    fn walk_enters_subvolumes_but_not_other_disks() {
        let table = vec![
            ("/".into(), mount("/dev/sda2", "btrfs")),
            ("/proc".into(), mount("proc", "proc")),
            ("/home".into(), mount("/dev/sda2", "btrfs")),
            ("/mnt/again".into(), mount("/dev/sda2", "btrfs")),
            ("/media/usb".into(), mount("/dev/sdb1", "ext4")),
        ];
        let m = Mounts::build(Path::new("/"), Path::new("/"), table);
        let seen = Mutex::new(HashSet::from([1u64]));
        let go = |p: &str, dev| m.crossing(Path::new(p), dev, 1, |d| seen.lock().unwrap().insert(d));
        assert_eq!(go("/usr", 1), Crossing::Enter);
        assert_eq!(go("/home", 2), Crossing::Enter);
        assert_eq!(go("/mnt/again", 2), Crossing::Leave(false));
        assert_eq!(go("/var/lib/machines", 3), Crossing::Enter);
        assert_eq!(go("/.snapshots", 4), Crossing::Leave(false));
        assert_eq!(go("/proc", 5), Crossing::Leave(false));
        assert_eq!(go("/media/usb", 6), Crossing::Leave(true));
    }

    /// A folder mounted a second time elsewhere on the same disk has the same
    /// device number, and used to be counted twice. Also: a scan root reached
    /// through a link still recognises the mounts below it.
    #[test]
    fn bind_mounts_and_linked_roots() {
        let table = vec![
            ("/".into(), mount("/dev/sda2", "ext4")),
            ("/srv/data".into(), mount("/dev/sda2", "ext4")),
        ];
        let m = Mounts::build(Path::new("/tmp/link"), Path::new("/srv"), table);
        assert_eq!(m.root.0, "/dev/sda2");
        assert_eq!(m.crossing(Path::new("/tmp/link/data"), 1, 1, |_| true), Crossing::Leave(true));
        assert_eq!(m.crossing(Path::new("/tmp/link/other"), 1, 1, |_| true), Crossing::Enter);
    }

    /// Totals must match what the disk says, whatever the folder's shape.
    #[cfg(unix)]
    #[test]
    fn totals_match_the_disk() {
        use std::os::unix::fs::MetadataExt;
        let root = std::env::temp_dir().join(format!("diskhoji-scan-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("big/deep")).unwrap();
        fs::create_dir(root.join("empty")).unwrap();
        for i in 0..1500 {
            fs::write(root.join(format!("big/f{i}")), vec![1u8; 10 + i * 3]).unwrap();
        }
        fs::write(root.join("big/deep/x.bin"), vec![2u8; 100_000]).unwrap();
        fs::hard_link(root.join("big/deep/x.bin"), root.join("empty/again.bin")).unwrap();
        std::os::unix::fs::symlink("/", root.join("loop")).unwrap();
        fn disk(p: &Path, seen: &mut HashSet<u64>) -> u64 {
            let m = fs::symlink_metadata(p).unwrap();
            let own = if seen.insert(m.ino()) { m.blocks() * 512 } else { 0 };
            if !m.is_dir() {
                return own;
            }
            own + fs::read_dir(p).unwrap().map(|e| disk(&e.unwrap().path(), seen)).sum::<u64>()
        }
        let want = disk(&root, &mut HashSet::new());
        let prog = Progress::new();
        let r = scan_root(&root, &prog, &ScanOptions::default()).unwrap();
        assert_eq!(r.root.files, 1503);
        assert_eq!(r.root.subdirs, 3);
        assert_eq!(r.root.size, want);
        assert_eq!(prog.files.load(Ordering::Relaxed), 1503);
        assert_eq!(prog.bytes.load(Ordering::Relaxed), want);
        assert_eq!(prog.errors.load(Ordering::Relaxed), 0);
        fs::remove_dir_all(&root).unwrap();
    }

    /// Files we can name but not measure are listed and reported, not dropped.
    #[cfg(unix)]
    #[test]
    fn locked_files_are_listed_and_reported() {
        use std::os::unix::fs::PermissionsExt;
        if unsafe { libc::geteuid() } == 0 {
            return; // root can read everything
        }
        let root = std::env::temp_dir().join(format!("diskhoji-locked-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("locked/sub")).unwrap();
        fs::write(root.join("locked/a.key"), "x").unwrap();
        fs::set_permissions(root.join("locked"), fs::Permissions::from_mode(0o444)).unwrap();
        let prog = Progress::new();
        let r = scan_root(&root, &prog, &ScanOptions::default());
        fs::set_permissions(root.join("locked"), fs::Permissions::from_mode(0o755)).unwrap();
        fs::remove_dir_all(&root).unwrap();
        let r = r.unwrap().root;
        assert_eq!((r.files, r.subdirs), (1, 2));
        assert_eq!(prog.errors.load(Ordering::Relaxed), 2);
    }

    /// Not a check: `DK_BENCH=/path cargo test --release -- --ignored --nocapture bench`
    #[test]
    #[ignore]
    fn bench() {
        let path = std::env::var("DK_BENCH").unwrap();
        let runs = std::env::var("DK_RUNS").ok().and_then(|t| t.parse().ok()).unwrap_or(3);
        for _ in 0..runs {
            let prog = Progress::new();
            let t = std::time::Instant::now();
            let r = scan_root(Path::new(&path), &prog, &ScanOptions::default()).unwrap();
            let scan = t.elapsed();
            let (files, dirs, bytes) = (r.root.files, r.root.subdirs + 1, r.root.size);
            let meta = FlattenMeta {
                root_path: path.clone(), elapsed_ms: 0, generation: 1, errors: 0, skipped: 0,
                multi: false, is_volume: false, volumes: r.volumes,
            };
            let store = flatten(r.root, meta);
            println!(
                "BENCH scan {scan:.2?} total {:.2?} files {files} dirs {dirs} bytes {bytes} errors {} nodes {} other {:?}",
                t.elapsed(), prog.errors.load(Ordering::Relaxed), store.nodes.len(), prog.other_disks.lock().unwrap()
            );
            if std::env::var("DK_ERRORS").is_ok() {
                println!("{}", prog.err_paths.lock().unwrap().join("\n"));
            }
        }
    }
}
