//! The native window. This file holds the state and the frame; `look` has the
//! colours and small widgets, `chart` the four charts, `lists` the left side,
//! `dialogs` everything that opens on top.

mod chart;
mod dialogs;
mod lists;
mod look;

use crate::scan::{self, ScanOptions, Store};
use crate::treemap::{SLOT_FREE, SLOT_SMALL, SLOT_UNKNOWN};
use crate::{
    list_roots, open_terminal, open_with_default, remove_path, reveal_in_file_manager,
    sorted_children, start_scan, store_disk_usage, treemap_extras, App as Core, RootEntry,
    ScanTarget, SortKey,
};
use eframe::egui::{
    self, Align2, Color32, FontFamily, FontId, Pos2, Rect, RichText, Rounding, Sense, Stroke,
    TextStyle, Vec2,
};
use lists::{Item, Tab};
use look::*;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

const UNITS: [&str; 6] = ["B", "KiB", "MiB", "GiB", "TiB", "PiB"];

fn fmt_bytes(n: u64) -> String {
    let mut v = n as f64;
    let mut u = 0;
    while v >= 1024.0 && u < UNITS.len() - 1 {
        v /= 1024.0;
        u += 1;
    }
    if u == 0 || v >= 100.0 {
        format!("{:.0} {}", v, UNITS[u])
    } else if v >= 10.0 {
        format!("{:.1} {}", v, UNITS[u])
    } else {
        format!("{:.2} {}", v, UNITS[u])
    }
}

fn fmt_n(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn n_files(n: u64) -> String {
    format!("{} file{}", fmt_n(n), if n == 1 { "" } else { "s" })
}

fn fmt_pct(p: f64) -> String {
    if p >= 10.0 {
        format!("{:.0}%", p)
    } else {
        format!("{:.1}%", p)
    }
}

fn hex(c: &str) -> Color32 {
    let b = u32::from_str_radix(&c[1..], 16).unwrap_or(0);
    Color32::from_rgb((b >> 16) as u8, (b >> 8) as u8, b as u8)
}

/// How long ago something changed, in words.
fn ago(now: i64, then: i64) -> String {
    if then <= 0 {
        return "at an unknown time".into();
    }
    let d = (now - then).max(0) / 86_400;
    let n = |v: i64, unit: &str| format!("{v} {unit}{} ago", if v == 1 { "" } else { "s" });
    match d {
        0 => "today".into(),
        1 => "yesterday".into(),
        2..=30 => n(d, "day"),
        31..=364 => n(((d as f64 / 30.4).round() as i64).clamp(1, 11), "month"),
        _ => {
            let y = format!("{:.1}", d as f64 / 365.25);
            let y = y.trim_end_matches(".0");
            format!("{y} year{} ago", if y == "1" { "" } else { "s" })
        }
    }
}

/// Last part of a path, or the path itself for a disk's root.
fn leaf(path: &str) -> String {
    path.rsplit(['/', '\\']).find(|p| !p.is_empty()).unwrap_or(path).to_string()
}

#[derive(Clone, Copy, PartialEq)]
pub enum ThemeKind {
    Dark,
    Light,
}

#[derive(Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
enum View {
    City,
    Map,
    Rings,
    Grid,
}

#[derive(Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
enum ColorMode {
    Type,
    Folder,
    Age,
}

/// What the window remembers between runs (diskhoji-ui.json).
#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct UiPrefs {
    view: View,
    color_mode: ColorMode,
    /// 3D height shows size instead of age
    tall_is_big: bool,
    /// free and unmeasured space stand in the chart too
    whole_disk: bool,
    /// the left side is folded to icons
    shut: bool,
}

impl Default for UiPrefs {
    fn default() -> Self {
        UiPrefs { view: View::City, color_mode: ColorMode::Type, tall_is_big: false, whole_disk: false, shut: false }
    }
}

#[derive(Clone)]
struct Props {
    name: String,
    path: String,
    dir: bool,
    size: u64,
    files: u32,
    subdirs: u32,
    mtime: i64,
    pct_parent: f64,
    pct_total: f64,
    ext: String,
}

/// Age buckets for colour by age, oldest last.
const AGE_BUCKETS: [(&str, i64); 6] = [
    ("This week", 7 * 86_400),
    ("This month", 31 * 86_400),
    ("Six months", 183 * 86_400),
    ("This year", 366 * 86_400),
    ("Three years", 3 * 366 * 86_400),
    ("Older", i64::MAX),
];

fn age_bucket(now: i64, mtime: i64) -> usize {
    let age = now - mtime;
    AGE_BUCKETS.iter().position(|b| age < b.1).unwrap_or(AGE_BUCKETS.len() - 1)
}

fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Figures of the current scan, read once so frames stay cheap.
struct Snap {
    root: String,
    bytes: u64,
    files: u64,
    errors: u64,
    skipped: u64,
    disk_total: u64,
    disk_used: u64,
    disk_free: u64,
    /// the scan covers whole disks, so what is missing was not measurable
    whole: bool,
    kinds: [(u64, u64); 9],
    top: u64,
}

/// The pop-up: what it is about and the block it stands beside.
#[derive(Clone)]
struct Pop {
    id: u32,
    left: f32,
    right: f32,
    y: f32,
    area: Rect,
}

/// The copy that stays when duplicates are deleted.
#[derive(Clone)]
struct Keeper {
    path: String,
    size: u64,
    mtime: i64,
}

enum Act {
    Zoom(u32),
    ZoomParent(u32),
    Select(u32),
    /// ctrl-click: add/remove from the multi-selection
    ToggleSelect(u32),
    AskDelete(u32),
    /// delete everything currently selected
    AskDeleteSelected,
    Reveal(u32),
    Open(u32),
    Terminal(u32),
    CopyPath(u32),
    Props(u32),
    RescanFolder(u32),
    ExportCsv(u32),
    /// expand ancestors + scroll the list to a node
    Locate(u32),
}

#[derive(Clone)]
struct DelTarget {
    id: u32,
    gen: u64,
    name: String,
    path: String,
    size: u64,
    dir: bool,
    files: u32,
}

type DeleteResults = Arc<std::sync::Mutex<Option<Vec<(DelTarget, std::io::Result<()>)>>>>;

pub struct Native {
    core: Arc<Core>,
    theme_kind: ThemeKind,
    prefs: UiPrefs,
    art: crate::art::Art,
    chart: chart::Chart,
    snap: Option<Snap>,
    gen_seen: u64,
    /// bumped by every deletion: same scan, different content
    changes: u32,
    now: i64,
    /// the folder the chart shows
    zoom: u32,
    sel: Option<u32>,
    /// every selected node (ctrl-click); `sel` is the most recent one
    sel_multi: BTreeSet<u32>,
    /// the kind being spotlighted
    kind: Option<u8>,
    pop: Option<Pop>,
    menu_for: Option<u32>,
    // the left side
    tab: Tab,
    rows: Vec<Item>,
    /// where each row starts, then the full height; right for `rows_w` only
    tops: Vec<f32>,
    rows_w: f32,
    /// `rows` must be worked out again
    stale: bool,
    title: String,
    sub: String,
    list_key: (Tab, String),
    open: HashSet<u32>,
    unrolled: HashSet<&'static str>,
    sort: (SortKey, bool),
    search: String,
    typed_at: Option<Instant>,
    focus_search: bool,
    scroll_to: Option<u32>,
    // findings, worked out in the background
    found: Option<Arc<crate::insights::Insights>>,
    finding: Arc<AtomicBool>,
    wasted: u64,
    /// a duplicate search was running last frame
    was_busy: bool,
    // deleting
    delete_target: Option<Vec<DelTarget>>,
    /// which copy must still exist when the duplicates go
    keeper: Option<Keeper>,
    pending_delete: Option<(DeleteResults, usize, bool)>,
    props: Option<Props>,
    trash_confirm: Option<u64>,
    trash_busy: Option<Arc<std::sync::Mutex<Option<Result<u64, String>>>>>,
    show_gaps: bool,
    // scanning
    picked: Arc<std::sync::Mutex<Option<Option<String>>>>,
    picking: bool,
    excludes_text: String,
    skip_hidden: bool,
    /// open this path again once a folder rescan lands
    restore_zoom: Option<String>,
    path_input: String,
    roots: Vec<RootEntry>,
    volumes: usize,
    scan_started: Option<Instant>,
    show_start: bool,
    shown_at: Instant,
    toast: Option<(String, Instant, bool)>,
    pending_copy: Option<String>,
    show_about: bool,
    voyage: Option<crate::voyage::Voyage>,
    auto_update: bool,
    update: Arc<std::sync::Mutex<UpdateState>>,
    elevated: bool,
    show_elevate: bool,
    elevate_never: bool,
    // unix: the pkexec/osascript child while its dialog is up (always None on
    // Windows, where consent resolves at once)
    elevate_child: Option<std::process::Child>,
    elevate_err: Option<String>,
}

#[cfg(target_os = "linux")]
const ELEVATE_HOW: &str =
    "Your system will ask for your password, the same way it does for other admin tools.";
#[cfg(target_os = "macos")]
const ELEVATE_HOW: &str = "macOS will ask for your password in its usual dialog.";
#[cfg(windows)]
const ELEVATE_HOW: &str = "Windows will show its usual permission prompt.";

#[cfg(target_os = "linux")]
pub(crate) fn pick_folder_blocking() -> Option<String> {
    for (cmd, args) in [
        ("zenity", &["--file-selection", "--directory"][..]),
        ("kdialog", &["--getexistingdirectory", "."][..]),
    ] {
        match std::process::Command::new(cmd).args(args).output() {
            Ok(out) if out.status.success() => {
                let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !s.is_empty() {
                    return Some(s);
                }
            }
            Ok(_) => return None, // dialog shown, user cancelled
            Err(_) => continue,   // tool not installed, try the next
        }
    }
    None
}

#[cfg(target_os = "macos")]
pub(crate) fn pick_folder_blocking() -> Option<String> {
    let out = std::process::Command::new("osascript")
        .args(["-e", "POSIX path of (choose folder)"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (!s.is_empty()).then_some(s)
}

#[cfg(windows)]
pub(crate) fn pick_folder_blocking() -> Option<String> {
    let out = std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-Command",
            "Add-Type -AssemblyName System.Windows.Forms; \
             $d = New-Object System.Windows.Forms.FolderBrowserDialog; \
             if ($d.ShowDialog() -eq 'OK') { $d.SelectedPath }",
        ])
        .output()
        .ok()?;
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (!s.is_empty()).then_some(s)
}

// ---------- update checker (GitHub releases, no extra deps: shells to curl) ----------

#[derive(Clone)]
enum UpdateState {
    Idle, // default: no check has run — the app has made no network call
    Checking,
    UpToDate,
    Available { ver: String, url: String },
    Failed,
}

fn parse_ver(s: &str) -> Option<(u32, u32, u32)> {
    let s = s.trim().trim_start_matches('v');
    let mut it = s.split(|c: char| c == '.' || c == '-' || c == '+');
    let a = it.next()?.parse().ok()?;
    let b = it.next()?.parse().ok()?;
    let c = it.next().unwrap_or("0").parse().unwrap_or(0);
    Some((a, b, c))
}

fn fetch_latest_release() -> Option<(String, String)> {
    let out = std::process::Command::new("curl")
        .args([
            "-fsSL",
            "--max-time",
            "8",
            "-H",
            "Accept: application/vnd.github+json",
            "https://api.github.com/repos/singhpratech/diskhoji/releases/latest",
        ])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    let tag = v.get("tag_name")?.as_str()?.to_string();
    let url = v
        .get("html_url")
        .and_then(|u| u.as_str())
        .unwrap_or("https://github.com/singhpratech/diskhoji/releases")
        .to_string();
    Some((tag, url))
}

fn spawn_update_check(slot: Arc<std::sync::Mutex<UpdateState>>) {
    if let Ok(mut g) = slot.lock() {
        *g = UpdateState::Checking;
    }
    std::thread::spawn(move || {
        let cur = parse_ver(env!("CARGO_PKG_VERSION")).unwrap_or((0, 0, 0));
        let st = match fetch_latest_release() {
            Some((tag, url)) => match parse_ver(&tag) {
                Some(latest) if latest > cur => UpdateState::Available { ver: tag, url },
                Some(_) => UpdateState::UpToDate,
                None => UpdateState::Failed,
            },
            None => UpdateState::Failed,
        };
        if let Ok(mut g) = slot.lock() {
            *g = st;
        }
    });
}

pub(crate) fn dirs_config() -> PathBuf {
    if let Ok(x) = std::env::var("XDG_CONFIG_HOME") {
        return PathBuf::from(x);
    }
    #[cfg(windows)]
    if let Ok(a) = std::env::var("APPDATA") {
        return PathBuf::from(a);
    }
    PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".into())).join(".config")
}

impl Native {
    fn new(cc: &eframe::CreationContext<'_>, core: Arc<Core>, takeover: Option<u32>) -> Self {
        // The pre-elevation instance is retired only HERE — our window and GL
        // context already exist — so an elevated launch that dies at startup
        // can never take the user's working window down with it.
        if let Some(pid) = takeover {
            crate::elevate::takeover(pid);
            #[cfg(target_os = "linux")]
            crate::elevate::revoke_root_x_access();
        }
        let read = |name: &str| std::fs::read_to_string(dirs_config().join(name)).unwrap_or_default();
        // light unless dark was chosen
        let theme_kind = if read("diskhoji-prefs").trim() == "dark" { ThemeKind::Dark } else { ThemeKind::Light };
        // update checks are opt-in: without this file nothing touches the network
        let auto_update = read("diskhoji-updatecheck").trim() == "on";
        let elevated = crate::elevate::is_elevated();
        let elevate_never = read("diskhoji-elevate").trim() == "never";
        let prefs: UiPrefs = serde_json::from_str(&read("diskhoji-ui.json")).unwrap_or_default();
        let (skip_hidden, excludes_text) = {
            let o = core.opts.read().unwrap();
            (o.skip_hidden, o.excludes.join(", "))
        };
        cc.egui_ctx.set_fonts(fonts());
        apply_style(&cc.egui_ctx, theme_kind);
        let roots = list_roots();
        let update = Arc::new(std::sync::Mutex::new(UpdateState::Idle));
        if auto_update {
            spawn_update_check(update.clone());
        }
        let mut me = Self {
            core,
            theme_kind,
            prefs,
            art: crate::art::Art::new(),
            chart: chart::Chart::default(),
            snap: None,
            gen_seen: 0,
            changes: 0,
            now: now_secs(),
            zoom: 0,
            sel: None,
            sel_multi: BTreeSet::new(),
            kind: None,
            pop: None,
            menu_for: None,
            tab: Tab::Folders,
            rows: Vec::new(),
            tops: Vec::new(),
            rows_w: 0.0,
            stale: true,
            title: String::new(),
            sub: String::new(),
            list_key: (Tab::Folders, String::new()),
            open: HashSet::new(),
            unrolled: HashSet::new(),
            sort: (SortKey::Size, true),
            search: String::new(),
            typed_at: None,
            focus_search: false,
            scroll_to: None,
            found: None,
            finding: Arc::new(AtomicBool::new(false)),
            wasted: 0,
            was_busy: false,
            delete_target: None,
            keeper: None,
            pending_delete: None,
            props: None,
            trash_confirm: None,
            trash_busy: None,
            show_gaps: false,
            picked: Arc::new(std::sync::Mutex::new(None)),
            picking: false,
            excludes_text,
            skip_hidden,
            restore_zoom: None,
            path_input: roots.first().map_or_else(|| "/".into(), |r| r.path.clone()),
            roots,
            volumes: crate::all_volumes().len(),
            scan_started: None,
            show_start: false,
            shown_at: Instant::now(),
            toast: None,
            pending_copy: None,
            show_about: false,
            voyage: None,
            auto_update,
            update,
            elevated,
            show_elevate: !elevated && !elevate_never,
            elevate_never,
            elevate_child: None,
            elevate_err: None,
        };
        me.reset_camera();
        me
    }

    fn toast(&mut self, msg: impl Into<String>, bad: bool) {
        self.toast = Some((msg.into(), Instant::now(), bad));
    }

    /// Read the figures again after a scan or a deletion.
    fn snapshot(&mut self) {
        let core = self.core.clone();
        let guard = core.store.read().unwrap();
        let Some(s) = guard.as_ref() else { return };
        let disk = store_disk_usage(s);
        self.now = now_secs();
        self.snap = Some(Snap {
            root: s.root_path.clone(),
            bytes: s.nodes[0].size,
            files: s.nodes[0].files as u64,
            errors: s.errors,
            skipped: s.skipped,
            disk_total: disk.total,
            disk_used: disk.used,
            disk_free: disk.free,
            whole: s.multi || s.is_volume,
            kinds: s.kind_totals(),
            top: s.largest.iter().map(|i| &s.nodes[*i as usize]).filter(|n| n.alive).map(|n| n.size).max().unwrap_or(0),
        });
        self.gen_seen = s.generation;
        self.stale = true;
    }

    /// Only the disk's own figures moved (the trash was emptied).
    fn remeasure(&mut self) {
        self.snapshot();
    }

    /// Node ids are places in one scan's table. Anything holding an id from
    /// the last scan must go with it.
    fn reset_view_state(&mut self) {
        self.zoom = 0;
        self.sel = None;
        self.sel_multi.clear();
        self.kind = None;
        self.pop = None;
        self.menu_for = None;
        self.delete_target = None;
        self.keeper = None;
        self.props = None;
        self.open.clear();
        self.unrolled.clear();
        self.search.clear();
        self.found = None;
        self.wasted = 0;
        self.stale = true;
        self.reset_camera();
        self.invalidate_map();
    }

    /// Fetch the clean-up findings, starting the work if nobody has.
    fn poll_findings(&mut self, ctx: &egui::Context) {
        if self.found.as_ref().is_some_and(|f| f.generation == self.gen_seen) {
            return;
        }
        if self.finding.load(Ordering::SeqCst) {
            ctx.request_repaint_after(std::time::Duration::from_millis(150));
            return;
        }
        let ready = self.core.found.try_lock().ok().and_then(|g| g.clone()).filter(|f| f.generation == self.gen_seen);
        if ready.is_some() {
            self.found = ready;
            self.stale = true;
            return;
        }
        self.finding.store(true, Ordering::SeqCst);
        let (core, flag, ctx) = (self.core.clone(), self.finding.clone(), ctx.clone());
        std::thread::spawn(move || {
            crate::findings(&core);
            flag.store(false, Ordering::SeqCst);
            ctx.request_repaint();
        });
    }

    fn save_prefs(&self) {
        let _ = std::fs::create_dir_all(dirs_config());
        if let Ok(s) = serde_json::to_string_pretty(&self.prefs) {
            let _ = std::fs::write(dirs_config().join("diskhoji-ui.json"), s);
        }
    }

    fn save_scan_opts(&self) {
        let o = ScanOptions {
            skip_hidden: self.skip_hidden,
            excludes: ScanOptions::parse_excludes(&self.excludes_text),
        };
        crate::save_opts(&o);
        *self.core.opts.write().unwrap() = o;
    }

    /// All selected ids (multi-selection, or just the primary one).
    fn selection(&self) -> Vec<u32> {
        if self.sel_multi.len() > 1 {
            self.sel_multi.iter().copied().collect()
        } else {
            self.sel.into_iter().collect()
        }
    }

    fn export_csv(&mut self, id: u32) {
        let core = self.core.clone();
        let guard = core.store.read().unwrap();
        let Some(s) = guard.as_ref() else { return };
        if (id as usize) >= s.nodes.len() {
            return;
        }
        let base = std::env::var("HOME")
            .or_else(|_| std::env::var("USERPROFILE"))
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("."));
        let dl = base.join("Downloads");
        let dir = if dl.is_dir() { dl } else { base };
        let stamp = now_secs();
        let name = format!("diskhoji-{}-{}.csv", crate::safe_name(&scan::path_of(s, id)), stamp);
        let out = dir.join(name);
        let res = std::fs::File::create(&out).and_then(|f| {
            let mut w = std::io::BufWriter::new(f);
            scan::export_csv(s, id, &mut w)
        });
        drop(guard);
        match res {
            Ok(rows) => self.toast(format!("Saved {} rows to {}", fmt_n(rows), out.display()), false),
            Err(e) => self.toast(format!("Couldn't save the CSV: {e}"), true),
        }
    }

    fn begin_scan(&mut self, target: ScanTarget) {
        match &target {
            ScanTarget::Path(p) => {
                if !p.is_dir() {
                    self.toast(format!("{} isn't a folder on this computer. Check the path and try again.", p.display()), true);
                    return;
                }
                self.path_input = p.to_string_lossy().into_owned();
            }
            ScanTarget::AllVolumes => self.path_input = scan::ALL_VOLUMES.to_string(),
        }
        self.scan_started = Some(Instant::now());
        self.pop = None;
        start_scan(self.core.clone(), target);
    }

    fn rescan_last(&mut self) {
        let t = self.core.last_target.lock().unwrap().clone();
        if let Some(t) = t {
            self.begin_scan(t);
        }
    }

    fn path_for(&self, id: u32) -> Option<String> {
        let core = self.core.clone();
        let guard = core.store.read().unwrap();
        guard.as_ref().and_then(|s| {
            if (id as usize) < s.nodes.len() {
                Some(scan::path_of(s, id))
            } else {
                None
            }
        })
    }

    fn apply(&mut self, a: Act) {
        match a {
            Act::Zoom(id) | Act::ZoomParent(id) => {
                let up = matches!(a, Act::ZoomParent(_));
                let core = self.core.clone();
                let guard = core.store.read().unwrap();
                let Some(s) = guard.as_ref().filter(|s| (id as usize) < s.nodes.len()) else { return };
                // a file has no inside: show the folder it is in
                let to = if up || !s.nodes[id as usize].is_dir { s.nodes[id as usize].parent } else { id };
                self.reveal(s, to);
                drop(guard);
                if to != self.zoom {
                    self.zoom = to;
                    (self.chart.zoom, self.chart.pan) = (1.0, Vec2::ZERO);
                    self.invalidate_map();
                }
                self.pop = None;
            }
            Act::Select(id) => {
                self.sel = Some(id);
                self.sel_multi.clear();
                self.sel_multi.insert(id);
                self.scroll_to = Some(id);
            }
            Act::ToggleSelect(id) => {
                if self.sel_multi.contains(&id) {
                    self.sel_multi.remove(&id);
                    self.sel = self.sel_multi.iter().next_back().copied();
                } else {
                    if let Some(p) = self.sel {
                        self.sel_multi.insert(p);
                    }
                    self.sel_multi.insert(id);
                    self.sel = Some(id);
                }
            }
            Act::Locate(id) => {
                let core = self.core.clone();
                let guard = core.store.read().unwrap();
                if let Some(s) = guard.as_ref().filter(|s| (id as usize) < s.nodes.len()) {
                    self.search.clear();
                    self.tab = Tab::Folders;
                    self.reveal(s, id);
                }
                drop(guard);
                self.fold(false);
                self.apply(Act::Select(id));
                self.scroll_to = Some(id);
            }
            Act::AskDelete(id) => {
                self.ask(&[id], None);
            }
            Act::AskDeleteSelected => {
                let ids = self.selection();
                self.ask(&ids, None);
            }
            Act::Terminal(id) => {
                if let Some(p) = self.path_for(id) {
                    open_terminal(&p);
                }
            }
            Act::Props(id) => {
                let core = self.core.clone();
                let guard = core.store.read().unwrap();
                if let Some(s) = guard.as_ref() {
                    if (id as usize) < s.nodes.len() && s.nodes[id as usize].alive {
                        let n = &s.nodes[id as usize];
                        let parent = if id == 0 { n.size } else { s.nodes[n.parent as usize].size };
                        self.props = Some(Props {
                            name: s.name(id).to_string(),
                            path: scan::path_of(s, id),
                            dir: n.is_dir,
                            size: n.size,
                            files: n.files,
                            subdirs: n.subdirs,
                            mtime: n.mtime,
                            pct_parent: 100.0 * n.size as f64 / parent.max(1) as f64,
                            pct_total: 100.0 * n.size as f64 / s.nodes[0].size.max(1) as f64,
                            ext: if n.is_dir { String::new() } else { s.exts[n.ext as usize].name.clone() },
                        });
                    }
                }
            }
            Act::RescanFolder(id) => {
                let (gen, path) = {
                    let core = self.core.clone();
                    let guard = core.store.read().unwrap();
                    match guard.as_ref() {
                        Some(s) if (id as usize) < s.nodes.len() => (s.generation, scan::path_of(s, id)),
                        _ => return,
                    }
                };
                if id == 0 {
                    self.rescan_last();
                    return;
                }
                // keep the user where they are once the fresh tree lands
                self.restore_zoom = Some(self.path_for(self.zoom).unwrap_or(path.clone()));
                self.scan_started = Some(Instant::now());
                self.path_input = path;
                if let Err(e) = crate::rescan_subtree(self.core.clone(), id, gen) {
                    self.restore_zoom = None;
                    self.toast(e, true);
                }
            }
            Act::ExportCsv(id) => self.export_csv(id),
            Act::Reveal(id) => {
                if let Some(p) = self.path_for(id) {
                    reveal_in_file_manager(&p);
                }
            }
            Act::Open(id) => {
                if let Some(p) = self.path_for(id) {
                    open_with_default(&p);
                }
            }
            Act::CopyPath(id) => {
                self.pending_copy = self.path_for(id);
            }
        }
    }

    /// Unfold the list down to a node.
    fn reveal(&mut self, s: &Store, id: u32) {
        for a in scan::ancestors_of(s, id) {
            self.stale |= self.open.insert(a);
        }
        self.scroll_to = Some(id);
    }

    /// Open the delete dialog. Nothing is touched until it is answered.
    fn ask(&mut self, ids: &[u32], keeper: Option<Keeper>) {
        let targets = self.del_targets(ids);
        if targets.is_empty() {
            self.toast("That can't be deleted from here. It is the scanned folder itself or a disk.", true);
        } else {
            self.pop = None;
            self.keeper = keeper;
            self.delete_target = Some(targets);
        }
    }

    /// Build delete targets for a set of ids, dropping protected roots and
    /// anything nested inside another chosen item (its parent takes it).
    fn del_targets(&self, ids: &[u32]) -> Vec<DelTarget> {
        let core = self.core.clone();
        let guard = core.store.read().unwrap();
        let Some(s) = guard.as_ref() else { return Vec::new() };
        let valid: Vec<u32> = ids
            .iter()
            .copied()
            .filter(|id| (*id as usize) < s.nodes.len() && s.nodes[*id as usize].alive && !scan::is_protected(s, *id))
            .collect();
        let set: BTreeSet<u32> = valid.iter().copied().collect();
        valid
            .into_iter()
            .filter(|id| !scan::ancestors_of(s, *id).iter().any(|a| set.contains(a)))
            .map(|id| {
                let n = &s.nodes[id as usize];
                DelTarget {
                    id,
                    gen: s.generation,
                    name: s.name(id).to_string(),
                    path: scan::path_of(s, id),
                    size: n.size,
                    dir: n.is_dir,
                    files: n.files,
                }
            })
            .collect()
    }

    /// Validate against the generation captured when the modal opened, then
    /// run the filesystem removals on a worker thread — never on the UI
    /// thread, never while holding the store lock.
    fn do_delete(&mut self, targets: Vec<DelTarget>, to_trash: bool) {
        {
            let core = self.core.clone();
            let guard = core.store.read().unwrap();
            let Some(s) = guard.as_ref() else { return };
            for tgt in &targets {
                if s.generation != tgt.gen {
                    self.toast("The scan changed in the meantime, so nothing was deleted. Try again.", true);
                    return;
                }
                if scan::is_protected(s, tgt.id)
                    || tgt.id as usize >= s.nodes.len()
                    || !s.nodes[tgt.id as usize].alive
                    || scan::path_of(s, tgt.id) != tgt.path
                {
                    self.toast("That item has changed since the scan. Rescan, then try again.", true);
                    return;
                }
            }
        }
        let keeper = self.keeper.take();
        let slot: DeleteResults = Arc::new(std::sync::Mutex::new(None));
        let worker = slot.clone();
        let n = targets.len();
        std::thread::spawn(move || {
            let mut results = Vec::with_capacity(targets.len());
            for tgt in targets {
                // never remove a copy when the one being kept is gone or changed
                if keeper.as_ref().is_some_and(|k| !crate::insights::keeper_intact(&k.path, k.size, k.mtime)) {
                    let e = std::io::Error::other("the copy to keep has changed, so this one was left alone");
                    results.push((tgt, Err(e)));
                    continue;
                }
                let r = remove_path(&tgt.path, tgt.dir, to_trash);
                results.push((tgt, r));
            }
            if let Ok(mut g) = worker.lock() {
                *g = Some(results);
            }
        });
        self.pending_delete = Some((slot, n, to_trash));
    }

    fn poll_pending_delete(&mut self, ctx: &egui::Context) {
        let Some((slot, _, to_trash)) = &self.pending_delete else { return };
        let to_trash = *to_trash;
        ctx.request_repaint_after(std::time::Duration::from_millis(150));
        let done = slot.lock().ok().and_then(|mut g| g.take());
        let Some(results) = done else { return };
        self.pending_delete = None;
        let mut freed_total = 0u64;
        let mut ok = 0usize;
        let mut first_err: Option<String> = None;
        let mut last_name = String::new();
        {
            let core = self.core.clone();
            let mut guard = core.store.write().unwrap();
            for (tgt, r) in results {
                match r {
                    Err(e) => {
                        if first_err.is_none() {
                            first_err = Some(format!("{}: {}", tgt.name, e));
                        }
                    }
                    Ok(()) => {
                        ok += 1;
                        last_name = tgt.name.clone();
                        if let Some(s) = guard.as_mut() {
                            // the fs object is gone; only fix up the model if it
                            // still describes the generation we deleted from
                            if s.generation == tgt.gen
                                && (tgt.id as usize) < s.nodes.len()
                                && s.nodes[tgt.id as usize].alive
                            {
                                let (freed, _files) = scan::remove_subtree(s, tgt.id);
                                freed_total += freed;
                            }
                        }
                    }
                }
            }
            if let Some(s) = guard.as_ref() {
                while self.zoom != 0 && !s.nodes[self.zoom as usize].alive {
                    self.zoom = s.nodes[self.zoom as usize].parent;
                }
            }
        }
        if ok > 0 {
            self.sel = None;
            self.sel_multi.clear();
            self.pop = None;
            self.changes += 1;
            *self.core.found.lock().unwrap() = None;
            self.found = None;
            self.snapshot();
            self.invalidate_map();
            let verb = if to_trash { "Moved to trash" } else { "Deleted" };
            let what = if ok == 1 { last_name } else { format!("{} items", ok) };
            // trashed files still take up their space until the trash is emptied
            let space = if to_trash {
                format!("Empty the trash to free {}.", fmt_bytes(freed_total))
            } else {
                format!("{} freed.", fmt_bytes(freed_total))
            };
            self.toast(format!("{verb}: {what}. {space}"), false);
        }
        if let Some(e) = first_err {
            self.toast(format!("Couldn't delete {e}"), true);
        }
    }
}

// ---------- the frame ----------

impl eframe::App for Native {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let t = theme(self.theme_kind);
        let scanning = self.core.prog.scanning.load(Ordering::SeqCst);
        if !scanning {
            let gen = self.core.store.read().unwrap().as_ref().map_or(0, |s| s.generation);
            if gen != self.gen_seen && gen > 0 {
                self.snapshot();
                self.reset_view_state();
                self.show_start = false;
                self.shown_at = Instant::now();
                if let Some(p) = self.restore_zoom.take() {
                    let core = self.core.clone();
                    let g = core.store.read().unwrap();
                    if let Some((s, id)) = g.as_ref().and_then(|s| Some((s, scan::find_by_path(s, &p)?))) {
                        self.zoom = id;
                        self.reveal(s, id);
                    }
                }
            }
        }
        // a saved zoom from an older version could be out of range
        let z = ctx.zoom_factor();
        if !(0.8..=1.6).contains(&z) {
            ctx.set_zoom_factor(z.clamp(0.8, 1.6));
        }
        if scanning {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
            self.scanning_screen(ctx, &t);
        } else if self.show_start || self.snap.is_none() {
            self.start_screen(ctx, &t);
        } else {
            self.dashboard(ctx, &t);
        }
        self.about_dialog(ctx, &t);
        self.elevate_dialog(ctx, &t);
        self.game_window(ctx, &t);
        self.paint_toast(ctx, &t);
    }
}

impl Native {
    fn flip_theme(&mut self, ctx: &egui::Context) {
        self.theme_kind = if self.theme_kind == ThemeKind::Dark { ThemeKind::Light } else { ThemeKind::Dark };
        apply_style(ctx, self.theme_kind);
        let _ = std::fs::create_dir_all(dirs_config());
        let _ = std::fs::write(dirs_config().join("diskhoji-prefs"), if self.theme_kind == ThemeKind::Dark { "dark" } else { "light" });
    }

    fn theme_button(&mut self, ui: &mut egui::Ui, t: &Theme) {
        if self.icon_button(ui, t, if t.dark { "i-sun" } else { "i-moon" }, "", "Switch between light and dark", false).clicked() {
            self.flip_theme(ui.ctx());
        }
    }

    /// Play and About, wherever they are shown.
    fn pills(&mut self, ui: &mut egui::Ui, t: &Theme) {
        if self.icon_button(ui, t, "i-about", "About", "About Diskhoji", true).clicked() {
            self.show_about = true;
        }
        if self.icon_button(ui, t, "i-play", "Play", "Play The Seeker's Voyage, a small offline game", true).clicked() {
            self.voyage = Some(crate::voyage::Voyage::new());
        }
    }

    // ----- start -----
    fn start_screen(&mut self, ctx: &egui::Context, t: &Theme) {
        let mut go: Option<ScanTarget> = None;
        if self.picking {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
            if let Some(done) = self.picked.lock().ok().and_then(|mut g| g.take()) {
                self.picking = false;
                if let Some(p) = done {
                    self.path_input = p;
                }
            }
        }
        egui::CentralPanel::default().frame(egui::Frame::default().fill(t.bg).inner_margin(16.0)).show(ctx, |ui| {
            ui.horizontal(|ui| {
                if self.snap.is_some() && button(ui, t, "Back to the results", Btn::Line).clicked() {
                    self.show_start = false;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    self.pills(ui, t);
                    self.theme_button(ui, t);
                });
            });
            let w = 580.0f32.min(ui.available_width());
            let side = (ui.available_width() - w) / 2.0;
            let cards = self.roots.len() + usize::from(self.volumes > 1);
            let top = ((ui.available_height() - 330.0 - cards as f32 * 88.0) * 0.42).max(8.0);
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.add_space(top);
                ui.horizontal(|ui| {
                    ui.add_space(side);
                    ui.vertical(|ui| {
                        ui.set_width(w);
                        self.start_form(ui, t, w, &mut go);
                    });
                });
            });
        });
        if let Some(g) = go {
            self.begin_scan(g);
        }
    }

    fn start_form(&mut self, ui: &mut egui::Ui, t: &Theme, w: f32, go: &mut Option<ScanTarget>) {
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(60.0), Sense::hover());
            self.art.icon(ui.painter(), "logo", r, Color32::WHITE);
            ui.label(strong("Diskhoji", 42.0, t.ink));
            ui.label(text("खोजी", 32.0, t.ink3));
        });
        ui.label(text("See what fills your disk, then get the space back.", 18.0, t.ink2));
        ui.add_space(16.0);
        ui.horizontal(|ui| {
            let te = egui::TextEdit::singleline(&mut self.path_input).desired_width(w - 222.0).margin(egui::Margin::symmetric(12.0, 5.0)).min_size(Vec2::new(0.0, 36.0)).vertical_align(egui::Align::Center).font(font(16.0));
            let r = ui.add(te);
            if button(ui, t, "Browse", Btn::Line).clicked() && !self.picking {
                self.picking = true;
                let slot = self.picked.clone();
                std::thread::spawn(move || {
                    let r = pick_folder_blocking();
                    if let Ok(mut g) = slot.lock() {
                        *g = Some(r);
                    }
                });
            }
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if button(ui, t, "Scan folder", Btn::Go).clicked() || enter {
                *go = Some(ScanTarget::Path(PathBuf::from(self.path_input.trim())));
            }
        });
        ui.add_space(12.0);
        for r in self.roots.clone() {
            let used = if r.total > 0 { r.used as f32 / r.total as f32 } else { 0.0 };
            let free = format!("{} free of {}", fmt_bytes(r.free), fmt_bytes(r.total));
            if self.disk_card(ui, t, &r.label, &format!("{:.0}% full", used * 100.0), &r.path, &free, Some(used)) {
                *go = Some(ScanTarget::Path(PathBuf::from(&r.path)));
            }
        }
        if self.volumes > 1 && self.disk_card(ui, t, "Everything together", "", &format!("{} disks in one map", self.volumes), "", None) {
            *go = Some(ScanTarget::AllVolumes);
        }
        ui.add_space(4.0);
        let active = self.skip_hidden || !self.excludes_text.trim().is_empty();
        egui::CollapsingHeader::new(text(if active { "Scan options, some items are skipped" } else { "Scan options" }, 15.0, if active { t.gilt } else { t.ink2 })).id_salt("opts").show(ui, |ui| {
            let mut changed = ui.checkbox(&mut self.skip_hidden, text("Skip hidden files and folders", 15.0, t.ink)).changed();
            ui.horizontal(|ui| {
                ui.label(text("Skip these names", 15.0, t.ink));
                changed |= ui.add(egui::TextEdit::singleline(&mut self.excludes_text).hint_text("node_modules, *.iso, Cache*").desired_width(w - 190.0)).changed();
            });
            ui.label(text("Separate names with commas. * and ? stand for anything. Skipped items are left out of every size.", 13.5, t.ink3));
            if changed {
                self.save_scan_opts();
            }
        });
        if !self.elevated && ui.link(text("Restart as administrator to measure every folder", 14.5, t.gilt)).clicked() {
            self.elevate_err = None;
            self.show_elevate = true;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn disk_card(&mut self, ui: &mut egui::Ui, t: &Theme, name: &str, full: &str, path: &str, free: &str, used: Option<f32>) -> bool {
        let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), if used.is_some() { 80.0 } else { 64.0 }), Sense::click());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("Scan {name}, {path}. {full}")));
        let p = ui.painter();
        let on = resp.hovered() || resp.has_focus();
        p.rect(r, 12.0, if on { mix(t.panel, t.raised, 0.8) } else { t.panel }, Stroke::new(if on { 1.5_f32 } else { 1.0 }, if on { t.gold } else { t.line }));
        let (x, x2) = (r.left() + 16.0, r.right() - 16.0);
        p.text(Pos2::new(x, r.top() + 22.0), Align2::LEFT_CENTER, name, bold(16.5), t.ink);
        p.text(Pos2::new(x2, r.top() + 22.0), Align2::RIGHT_CENTER, full, bold(15.5), t.ink);
        let g = p.text(Pos2::new(x2, r.top() + 45.0), Align2::RIGHT_CENTER, free, font(14.0), t.ink2);
        put_left(p, fit(p, path, font(14.0), t.ink3, r.width() - g.width() - 44.0), x, r.top() + 45.0);
        if let Some(u) = used {
            let bar = Rect::from_min_max(Pos2::new(x, r.bottom() - 17.0), Pos2::new(x2, r.bottom() - 11.0));
            p.rect_filled(bar, 3.0, t.line);
            p.rect_filled(Rect::from_min_size(bar.min, Vec2::new(bar.width() * u.clamp(0.0, 1.0), 6.0)), 3.0, if u > 0.9 { t.danger } else { t.gold });
        }
        resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
    }

    // ----- scanning -----
    fn scanning_screen(&mut self, ctx: &egui::Context, t: &Theme) {
        let prog = &self.core.clone().prog;
        egui::CentralPanel::default().frame(egui::Frame::default().fill(t.bg)).show(ctx, |ui| {
            let r = ui.max_rect();
            let w = 520.0f32.min(r.width() - 60.0);
            let area = Rect::from_min_size(Pos2::new(r.center().x - w / 2.0, r.top() + r.height() * 0.28), Vec2::new(w, 300.0));
            let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(area));
            let ui = &mut ui;
            let bytes = prog.bytes.load(Ordering::Relaxed);
            let expected = prog.expected.load(Ordering::Relaxed);
            ui.label(text(format!("Scanning {}", self.path_input), 18.0, t.ink2));
            ui.label(strong(fmt_bytes(bytes), 60.0, t.ink));
            if expected > 0 {
                let (b, _) = ui.allocate_exact_size(Vec2::new(w, 9.0), Sense::hover());
                ui.painter().rect_filled(b, 4.5, t.line);
                let k = (bytes as f32 / expected as f32).clamp(0.0, 1.0);
                ui.painter().rect_filled(Rect::from_min_size(b.min, Vec2::new(w * k, 9.0)), 4.5, t.gold);
                ui.add_space(6.0);
            }
            let secs = self.scan_started.map_or(0.0, |s| s.elapsed().as_secs_f32());
            ui.label(text(format!("{} in {:.1} s", n_files(prog.files.load(Ordering::Relaxed)), secs), 17.0, t.ink2));
            let cur = prog.current.lock().unwrap().clone();
            let (b, _) = ui.allocate_exact_size(Vec2::new(w, 24.0), Sense::hover());
            put_left(ui.painter(), fit(ui.painter(), &cur, font(13.5), t.ink3, w), b.left(), b.center().y);
            ui.add_space(12.0);
            if button(ui, t, "Cancel scan", Btn::Line).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                prog.cancel.store(true, Ordering::SeqCst);
            }
        });
    }

    // ----- results -----
    fn dashboard(&mut self, ctx: &egui::Context, t: &Theme) {
        self.poll_pending_delete(ctx);
        self.poll_findings(ctx);
        let core = self.core.clone();
        let mut acts: Vec<Act> = Vec::new();
        let free = self.delete_target.is_none() && self.props.is_none() && self.trash_confirm.is_none() && !self.show_gaps && !self.show_about && !self.show_elevate && self.voyage.is_none();
        {
            let guard = core.store.read().unwrap();
            let Some(s) = guard.as_ref() else { return };
            if self.zoom as usize >= s.nodes.len() {
                self.zoom = 0;
            }
            if free {
                self.keys(ctx, s, &mut acts);
            }
            let bar = |c: Color32| egui::Frame::default().fill(c);
            egui::TopBottomPanel::top("top").frame(bar(t.panel).inner_margin(egui::Margin::symmetric(14.0, 9.0))).show(ctx, |ui| self.top_bar(ui, t, s, &mut acts));
            egui::TopBottomPanel::top("disk").frame(bar(t.panel).inner_margin(egui::Margin { left: 16.0, right: 16.0, top: 2.0, bottom: 10.0 })).show(ctx, |ui| self.disk_summary(ui, t));
            egui::TopBottomPanel::bottom("pick").exact_height(52.0).frame(bar(t.panel).inner_margin(egui::Margin::symmetric(16.0, 7.0))).show(ctx, |ui| self.bottom_bar(ui, t, s, &mut acts));
            let shut = self.prefs.shut;
            egui::SidePanel::left("rail").resizable(false).exact_width(if shut { 62.0 } else { 196.0 }).show_separator_line(false)
                .frame(bar(t.bg).inner_margin(egui::Margin::symmetric(8.0, 10.0))).show(ctx, |ui| self.rail(ui, t));
            if !shut {
                egui::SidePanel::left("side").resizable(true).default_width(356.0).width_range(280.0..=(ctx.screen_rect().width() - 196.0 - 500.0).clamp(280.0, 620.0))
                    .frame(bar(t.panel).inner_margin(egui::Margin { left: 14.0, right: 8.0, top: 10.0, bottom: 4.0 })).show(ctx, |ui| self.side(ui, t, s, &mut acts));
            }
            egui::CentralPanel::default().frame(bar(t.bg).inner_margin(egui::Margin::same(12.0))).show(ctx, |ui| {
                self.tools(ui, t, s);
                let r = ui.available_rect_before_wrap();
                self.chart(ui, t, s, &mut acts);
                let c = &self.chart;
                let moved = (c.yaw - chart::YAW).abs() + (c.pitch - chart::PITCH).abs() + (c.zoom - 1.0).abs() + c.pan.length() > 0.01;
                if self.prefs.view == View::City && moved {
                    let at = Rect::from_min_size(Pos2::new(r.right() - 122.0, r.top() + 10.0), Vec2::new(112.0, 36.0));
                    ui.painter().rect_filled(at, 8.0, t.raised);
                    let mut u = ui.new_child(egui::UiBuilder::new().max_rect(at));
                    if button(&mut u, t, "Reset view", Btn::Line).clicked() {
                        self.reset_camera();
                        self.pop = None;
                    }
                }
            });
            if free {
                self.popup(ctx, t, s, &mut acts);
            }
        }
        for a in acts {
            self.apply(a);
        }
        if let Some((_, n, to_trash)) = &self.pending_delete {
            let what = if *n == 1 { String::new() } else { format!(" {n} items") };
            let msg = if *to_trash { format!("Moving{what} to the trash…") } else { format!("Deleting{what}…") };
            egui::Area::new(egui::Id::new("busy")).anchor(Align2::CENTER_BOTTOM, Vec2::new(0.0, -64.0)).order(egui::Order::Tooltip).show(ctx, |ui| {
                card_frame(t).inner_margin(egui::Margin::symmetric(16.0, 10.0)).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(text(msg, 15.5, t.ink));
                    });
                });
            });
        }
        self.delete_dialog(ctx, t);
        self.props_dialog(ctx, t);
        self.trash_dialog(ctx, t);
        self.gaps_dialog(ctx, t);
    }

    fn top_bar(&mut self, ui: &mut egui::Ui, t: &Theme, s: &Store, acts: &mut Vec<Act>) {
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::hover());
            self.art.icon(ui.painter(), "logo", r, Color32::WHITE);
            ui.label(strong("Diskhoji", 21.0, t.ink));
            ui.add_space(6.0);
            let narrow = ui.ctx().screen_rect().width() < 1240.0;
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                self.menu(ui, t, acts);
                self.pills(ui, t);
                self.theme_button(ui, t);
                if self.icon_button(ui, t, "i-folders", if narrow { "" } else { "New scan" }, "Scan a different folder or disk", false).clicked() {
                    self.show_start = true;
                    self.shown_at = Instant::now();
                    self.roots = list_roots();
                    self.volumes = crate::all_volumes().len();
                    self.pop = None;
                }
                if self.icon_button(ui, t, "i-again", if narrow { "" } else { "Rescan" }, "Scan the same place again (F5)", false).clicked() {
                    self.rescan_last();
                }
                let w = if narrow { 190.0 } else { 250.0 };
                let hint = text("Find a file or folder", 15.0, t.ink3);
                let find = ui.add(egui::TextEdit::singleline(&mut self.search).hint_text(hint).desired_width(w).margin(egui::Margin::symmetric(12.0, 5.0)).vertical_align(egui::Align::Center));
                if std::mem::take(&mut self.focus_search) {
                    find.request_focus();
                }
                if find.changed() {
                    // a short pause keeps typing smooth on millions of files
                    self.typed_at = Some(Instant::now());
                    self.fold(false);
                }
                if find.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    self.search.clear();
                    self.stale = true;
                }
                if let Some(at) = self.typed_at {
                    if at.elapsed().as_millis() > 110 {
                        self.typed_at = None;
                        self.stale = true;
                    } else {
                        ui.ctx().request_repaint_after(std::time::Duration::from_millis(60));
                    }
                }
                if self.zoom != 0 {
                    let rest = ui.available_rect_before_wrap();
                    let mut u = ui.new_child(egui::UiBuilder::new().max_rect(rest).layout(egui::Layout::left_to_right(egui::Align::Center)));
                    self.trail(&mut u, t, s, acts);
                }
            });
        });
    }

    /// The way back up, shortened in the middle when it does not fit.
    fn trail(&mut self, ui: &mut egui::Ui, t: &Theme, s: &Store, acts: &mut Vec<Act>) {
        ui.spacing_mut().item_spacing.x = 0.0;
        let mut ids = scan::ancestors_of(s, self.zoom);
        ids.sort_unstable();
        ids.dedup();
        ids.retain(|i| *i != self.zoom);
        ids.push(self.zoom);
        let name = |id: u32| if id == 0 { leaf(&s.root_path) } else { s.name(id).to_string() };
        let room = ui.available_width() - 8.0;
        let f = |last: bool| if last { bold(15.0) } else { font(15.0) };
        let galleys: Vec<_> = ids.iter().map(|i| fit(ui.painter(), &name(*i), f(*i == self.zoom), t.ink, 190.0)).collect();
        let wide = |g: &Arc<egui::Galley>| g.size().x + 24.0;
        let mut used = wide(&galleys[0]) + if ids.len() > 1 { wide(&galleys[ids.len() - 1]) } else { 0.0 };
        let mut from = ids.len().saturating_sub(1).max(1);
        while from > 1 && used + wide(&galleys[from - 1]) + 24.0 < room {
            from -= 1;
            used += wide(&galleys[from]);
        }
        for (i, id) in ids.iter().enumerate() {
            if i > 0 && i < from {
                if i == 1 {
                    ui.label(text("/ …", 15.0, t.ink3));
                }
                continue;
            }
            if i > 0 {
                ui.label(text("/", 15.0, t.ink3));
            }
            let g = galleys[i].clone();
            let (r, resp) = ui.allocate_exact_size(Vec2::new(g.size().x + 14.0, 30.0), Sense::click());
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name(*id)));
            if resp.hovered() || resp.has_focus() {
                ui.painter().rect_filled(r, 7.0, t.hover);
            }
            put_left(ui.painter(), g, r.left() + 7.0, r.center().y);
            if resp.on_hover_text(scan::path_of(s, *id)).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                acts.push(Act::Zoom(*id));
            }
        }
    }

    fn menu(&mut self, ui: &mut egui::Ui, t: &Theme, acts: &mut Vec<Act>) {
        ui.menu_button(text("Menu", 15.5, t.ink2), |ui| {
            ui.set_min_width(230.0);
            let item = |ui: &mut egui::Ui, label: &str| {
                let hit = ui.add(egui::Button::new(text(label, 15.0, t.ink)).frame(false).min_size(Vec2::new(ui.available_width(), 29.0))).clicked();
                if hit {
                    ui.close_menu();
                }
                hit
            };
            if item(ui, "Export as CSV") {
                acts.push(Act::ExportCsv(self.zoom));
            }
            if item(ui, "Open terminal here") {
                acts.push(Act::Terminal(self.zoom));
            }
            if item(ui, "Empty the trash…") {
                self.trash_confirm = Some(crate::trash_info().0);
            }
            if !self.elevated && item(ui, "Measure every folder…") {
                self.elevate_err = None;
                self.show_elevate = true;
            }
        });
    }

    fn disk_summary(&mut self, ui: &mut egui::Ui, t: &Theme) {
        let Some(s) = &self.snap else { return };
        let (bytes, total, free, used) = (s.bytes, s.disk_total, s.disk_free, s.disk_used);
        let kinds = s.kinds;
        let other = used.saturating_sub(bytes);
        let away = if s.whole { "Not measured" } else { "Not scanned" };
        let gaps = match (s.errors, self.core.prog.other_disks.lock().unwrap().len()) {
            (0, 0) => None,
            (0, 1) => Some("1 other disk was left out".to_string()),
            (0, n) => Some(format!("{n} other disks were left out")),
            (1, _) => Some("1 folder couldn't be read".to_string()),
            (n, _) => Some(format!("{} folders couldn't be read", fmt_n(n))),
        };
        ui.horizontal(|ui| {
            ui.label(strong(fmt_bytes(bytes), 29.0, t.ink));
            let place = if s.root == scan::ALL_VOLUMES { "on all disks".to_string() } else { format!("in {}", s.root) };
            ui.label(text(format!("{place}, {}", n_files(s.files)), 15.5, t.ink2));
            if let Some(g) = gaps {
                if ui.link(text(g, 14.5, t.gilt).underline()).clicked() {
                    self.show_gaps = true;
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(text(format!("{} free of {}", fmt_bytes(free), fmt_bytes(total)), 15.5, t.ink2));
            });
        });
        // the ribbon: this scan by kind, the rest of the disk, free space
        let mut parts: Vec<(Option<u8>, &str, u64, Color32)> = (0..9u8).filter(|k| kinds[*k as usize].0 > 0).map(|k| (Some(k), scan::kind_name(k), kinds[k as usize].0, t.kinds[k as usize])).collect();
        parts.sort_by_key(|p| std::cmp::Reverse(p.2));
        let shown = parts.len();
        // a scan that is a sliver of its disk would leave nothing to see, so
        // then the ribbon is about the scan alone
        let sliver = bytes.saturating_mul(8) < used + free;
        if other > 0 && !sliver {
            parts.push((None, away, other, t.line));
        }
        if !sliver {
            parts.push((None, "Free", free, t.well));
        }
        let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 20.0), Sense::hover());
        ui.painter().rect(r, 6.0, t.well, Stroke::new(1.0_f32, t.line));
        let sum = parts.iter().map(|p| p.2).sum::<u64>().max(1) as f32;
        let mut x = r.left();
        let mut hit = None;
        for (i, (k, name, z, c)) in parts.iter().enumerate() {
            let w = r.width() * *z as f32 / sum;
            let b = Rect::from_min_max(Pos2::new(x, r.top()), Pos2::new((x + w - 1.5).max(x + 0.5), r.bottom()));
            x += w;
            let round = Rounding { nw: if i == 0 { 6.0 } else { 0.0 }, sw: if i == 0 { 6.0 } else { 0.0 }, ne: 0.0, se: 0.0 };
            if *name != "Free" {
                let dim = self.kind.is_some() && *k != self.kind;
                ui.painter().rect_filled(b, round, if dim { c.gamma_multiply(0.25) } else { *c });
            }
            let resp = ui.interact(b, ui.id().with(("part", i)), Sense::click()).on_hover_text(format!("{name}, {}", fmt_bytes(*z)));
            if resp.clicked() && k.is_some() {
                hit = *k;
            }
        }
        ui.add_space(1.0);
        // the key stays on one line: first it tightens, then the smallest
        // kinds give up their figure, which hovering still shows
        let list = &parts[..shown + usize::from(other > 0 && !sliver)];
        let row = ui.available_width();
        let (mut size, mut gap, mut told) = (14.0, 16.0, shown);
        let items = loop {
            let items: Vec<_> = list.iter().enumerate().map(|(i, (k, name, z, _))| {
                let on = k.is_some() && *k == self.kind;
                let a = if self.kind.is_some() && !on { 0.55 } else { 1.0 };
                let p = ui.painter();
                let g = p.layout_no_wrap(name.to_string(), if on { bold(size) } else { font(size) }, t.ink.gamma_multiply(a));
                let w = g.size().x;
                let v = (k.is_none() || i < told).then(|| p.layout_no_wrap(fmt_bytes(*z), font(size), t.ink3.gamma_multiply(a)));
                (g, w, v, on, a)
            }).collect();
            let need: f32 = items.iter().map(|(_, w, v, ..)| 17.0 + w + v.as_ref().map_or(0.0, |v| v.size().x + 5.0) + gap).sum::<f32>() - gap;
            if need <= row || told == 0 {
                break items;
            }
            if gap > 8.0 {
                (size, gap) = if gap > 12.0 { (13.5, 12.0) } else { (13.0, 8.0) };
            } else {
                told -= 1;
            }
        };
        let (line, _) = ui.allocate_exact_size(Vec2::new(row, 26.0), Sense::hover());
        let mut x = line.left();
        for ((k, name, z, c), (g, gw, v, on, a)) in list.iter().zip(items) {
            let w = 17.0 + gw + v.as_ref().map_or(0.0, |v| v.size().x + 5.0);
            let r = Rect::from_min_size(Pos2::new(x, line.top()), Vec2::new(w, 26.0));
            x += w + gap;
            let resp = ui.interact(r, ui.id().with(("key", *name)), if k.is_some() { Sense::click() } else { Sense::hover() });
            if on || resp.hovered() && k.is_some() || resp.has_focus() {
                ui.painter().rect_filled(r.expand2(Vec2::new(gap / 2.0 - 1.0, 0.0)), 7.0, if on { t.sel } else { t.hover });
            }
            ui.painter().rect_filled(Rect::from_center_size(Pos2::new(r.left() + 5.5, r.center().y), Vec2::splat(11.0)), 3.0, c.gamma_multiply(a));
            put_left(ui.painter(), g, r.left() + 17.0, r.center().y);
            if let Some(v) = v {
                put_left(ui.painter(), v, r.left() + 22.0 + gw, r.center().y);
            }
            let say = match k {
                None => format!("{name}, {}", fmt_bytes(*z)),
                Some(_) if on => format!("{name}, {}. Click to show every kind again.", fmt_bytes(*z)),
                Some(_) => format!("{name}, {}. Click to spotlight it in the chart.", fmt_bytes(*z)),
            };
            let resp = resp.on_hover_text(say);
            if k.is_some() && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                hit = *k;
            }
        }
        if let Some(k) = hit {
            self.spotlight(k);
        }
    }

    fn tools(&mut self, ui: &mut egui::Ui, t: &Theme, s: &Store) {
        let before = self.prefs.clone();
        let top = ui.cursor().top();
        let mut tabs = 0.0;
        ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), 38.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            const VIEWS: [(View, &str); 4] = [(View::City, "3D"), (View::Map, "Map"), (View::Rings, "Rings"), (View::Grid, "Grid")];
            let gs: Vec<_> = VIEWS.iter().map(|(v, l)| {
                let on = self.prefs.view == *v;
                ui.painter().layout_no_wrap(l.to_string(), if on { bold(15.5) } else { font(15.5) }, if on { ON_GOLD } else { t.ink2 })
            }).collect();
            let w: f32 = gs.iter().map(|g| g.size().x + 28.0).sum::<f32>() + 6.0;
            let (r, _) = ui.allocate_exact_size(Vec2::new(w, 36.0), Sense::hover());
            ui.painter().rect(r, 9.0, t.panel, Stroke::new(1.0_f32, t.line));
            let mut x = r.left() + 3.0;
            for ((v, l), g) in VIEWS.iter().zip(gs) {
                let b = Rect::from_min_size(Pos2::new(x, r.top() + 3.0), Vec2::new(g.size().x + 28.0, 30.0));
                x = b.right();
                let on = self.prefs.view == *v;
                let resp = ui.interact(b, ui.id().with(*l), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
                resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, on, *l));
                if on || resp.hovered() || resp.has_focus() {
                    ui.painter().rect_filled(b, 7.0, if on { t.gold } else { t.hover });
                }
                put_left(ui.painter(), g, b.left() + 14.0, b.center().y);
                if resp.clicked() {
                    self.prefs.view = *v;
                }
            }
            tabs = w;
        });
        // what sits beside the tabs moves under them when the window is narrow
        let whole = scan::volume_of(s, self.zoom).is_some() && matches!(self.prefs.view, View::City | View::Map);
        let city = self.prefs.view == View::City;
        let rest = 200.0 + if city { 150.0 } else { 0.0 } + if whole { 115.0 } else { 0.0 };
        let age = self.prefs.color_mode == ColorMode::Age;
        let wide = ui.available_width();
        let beside = tabs + 16.0 + rest < wide;
        let words = rest < wide;
        let row = if beside {
            Rect::from_min_max(Pos2::new(ui.max_rect().left() + tabs + 16.0, top), Pos2::new(ui.max_rect().right(), top + 38.0))
        } else {
            ui.allocate_exact_size(Vec2::new(wide, 38.0), Sense::hover()).0
        };
        let mut u = ui.new_child(egui::UiBuilder::new().max_rect(row).layout(egui::Layout::left_to_right(egui::Align::Center)));
        let below;
        {
            let ui = &mut u;
            if words {
                ui.label(text("Colour", 14.5, t.ink3));
            }
            const COLOURS: [(ColorMode, &str); 3] = [(ColorMode::Type, "Kind of file"), (ColorMode::Folder, "Folder"), (ColorMode::Age, "Last changed")];
            egui::ComboBox::from_id_salt("colour").width(118.0).selected_text(COLOURS.iter().find(|c| c.0 == self.prefs.color_mode).unwrap().1).show_ui(ui, |ui| {
                for (m, l) in COLOURS {
                    ui.selectable_value(&mut self.prefs.color_mode, m, l);
                }
            });
            if city {
                if words {
                    ui.label(text("Height", 14.5, t.ink3));
                }
                egui::ComboBox::from_id_salt("height").width(70.0).selected_text(if self.prefs.tall_is_big { "Size" } else { "Age" }).show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.prefs.tall_is_big, false, "Age");
                    ui.selectable_value(&mut self.prefs.tall_is_big, true, "Size");
                });
            }
            if whole {
                ui.checkbox(&mut self.prefs.whole_disk, text("Whole disk", 14.5, t.ink2)).on_hover_text("Also show free space and space that could not be measured");
            }
            // the key to the age colours must be readable, the hints are a nicety
            below = age && ui.available_width() < 430.0;
            if !below {
                self.note(ui, t);
            }
        }
        if below {
            ui.allocate_ui_with_layout(Vec2::new(wide, 28.0), egui::Layout::left_to_right(egui::Align::Center), |ui| self.note(ui, t));
        }
        ui.add_space(4.0);
        let p = &self.prefs;
        if before.view != p.view || before.color_mode != p.color_mode || before.tall_is_big != p.tall_is_big || before.whole_disk != p.whole_disk {
            self.pop = None;
            self.save_prefs();
        }
    }

    /// One line that says how to read the chart.
    fn note(&self, ui: &mut egui::Ui, t: &Theme) {
        if self.prefs.color_mode == ColorMode::Age {
            ui.add_space(4.0);
            for (i, (l, _)) in AGE_BUCKETS.iter().enumerate() {
                let g = ui.painter().layout_no_wrap(l.to_string(), font(13.5), t.ink3);
                if ui.available_width() < g.size().x + 24.0 {
                    break;
                }
                let (r, _) = ui.allocate_exact_size(Vec2::new(g.size().x + 18.0, 20.0), Sense::hover());
                ui.painter().rect_filled(Rect::from_center_size(Pos2::new(r.left() + 6.0, r.center().y), Vec2::splat(12.0)), 3.0, t.ages[i]);
                put_left(ui.painter(), g, r.left() + 16.0, r.center().y);
            }
            return;
        }
        let left_out = self.chart.files_left_out;
        let s = match self.prefs.view {
            View::City if self.prefs.tall_is_big => "Taller is bigger. Drag to turn, scroll to zoom.".to_string(),
            View::City => "Taller is older. Drag to turn, scroll to zoom.".into(),
            View::Map if self.prefs.color_mode == ColorMode::Folder => "Area is size. Each colour is one folder.".into(),
            View::Map => "Area is size. Same colours as the bar above.".into(),
            View::Rings => "Each ring is one folder deeper.".into(),
            View::Grid if left_out > 0 => format!("The largest files, one square each. {} smaller ones aren't shown.", fmt_n(left_out as u64)),
            View::Grid => "One square per file, stronger is bigger.".into(),
        };
        let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), Sense::hover());
        // one whole sentence reads better than two with the end cut off
        let whole = ui.painter().layout_no_wrap(s.clone(), font(14.0), t.ink3).size().x < r.width() - 8.0;
        let s = if whole { s.as_str() } else { s.split_inclusive(". ").next().unwrap_or("").trim_end() };
        let g = ui.painter().layout_no_wrap(s.to_owned(), font(14.0), t.ink3);
        if g.size().x < r.width() - 8.0 {
            put_left(ui.painter(), g, r.left() + 6.0, r.center().y);
        }
    }

    fn bottom_bar(&mut self, ui: &mut egui::Ui, t: &Theme, s: &Store, acts: &mut Vec<Act>) {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let many = self.sel_multi.len();
            let sel = self.sel.filter(|i| (*i as usize) < s.nodes.len() && s.nodes[*i as usize].alive);
            if self.pop.is_none() {
                if let Some(id) = sel {
                    if many > 1 {
                        if button(ui, t, "Delete…", Btn::Bad).clicked() {
                            acts.push(Act::AskDeleteSelected);
                        }
                    } else {
                        if !scan::is_protected(s, id) && button(ui, t, "Delete…", Btn::Bad).clicked() {
                            acts.push(Act::AskDelete(id));
                        }
                        if button(ui, t, "Show in folder", Btn::Quiet).clicked() {
                            acts.push(Act::Reveal(id));
                        }
                        if button(ui, t, "Open", Btn::Quiet).clicked() {
                            acts.push(Act::Open(id));
                        }
                    }
                }
            }
            let r = ui.available_rect_before_wrap();
            let (p, mid) = (ui.painter(), r.center().y);
            match sel {
                None => {
                    put_left(p, fit(p, "Click anything to see what it is. Double-click a folder to go inside.", font(15.0), t.ink3, r.width()), r.left(), mid);
                }
                Some(_) if many > 1 => {
                    let z: u64 = self.sel_multi.iter().map(|i| s.nodes[*i as usize].size).sum();
                    put_left(p, fit(p, &format!("{} items selected, {}", fmt_n(many as u64), fmt_bytes(z)), bold(15.0), t.ink, r.width()), r.left(), mid);
                }
                Some(id) => {
                    let n = &s.nodes[id as usize];
                    let files = if n.is_dir { format!(", {}", n_files(n.files as u64)) } else { String::new() };
                    let facts = format!("{}{files}, changed {}", fmt_bytes(n.size), ago(self.now, n.mtime));
                    let place = if id == 0 { String::new() } else { scan::path_of(s, n.parent) };
                    let name = p.layout_no_wrap(s.name(id).to_owned(), bold(15.0), t.ink);
                    let all = if place.is_empty() { facts.clone() } else { format!("{facts}, in {place}") };
                    let one = p.layout_no_wrap(all, font(15.0), t.ink2);
                    if name.size().x + one.size().x + 26.0 < r.width() {
                        let w = put_left(p, name, r.left(), mid);
                        put_left(p, one, r.left() + w + 12.0, mid);
                    } else {
                        // too much for one line: the path gets a line of its own
                        let facts = p.layout_no_wrap(facts, font(14.0), t.ink2);
                        let w = put_left(p, fit_path(p, s.name(id), bold(14.5), t.ink, r.width() - facts.size().x - 14.0), r.left(), mid - 9.5);
                        put_left(p, facts, r.left() + w + 12.0, mid - 9.5);
                        put_left(p, fit_path(p, &place, font(13.5), t.ink3, r.width() - 14.0), r.left(), mid + 10.5);
                    }
                    ui.interact(r, ui.id().with("whole path"), Sense::hover()).on_hover_text(scan::path_of(s, id));
                }
            }
        });
    }

    fn keys(&mut self, ctx: &egui::Context, s: &Store, acts: &mut Vec<Act>) {
        use egui::Key::*;
        let typing = ctx.wants_keyboard_input();
        let (hit, cmd): (Vec<egui::Key>, bool) = ctx.input(|i| {
            (i.events.iter().filter_map(|e| match e { egui::Event::Key { key, pressed: true, .. } => Some(*key), _ => None }).collect(), i.modifiers.command)
        });
        if ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy))) && !typing {
            acts.extend(self.sel.map(Act::CopyPath));
        }
        for key in hit {
            match key {
                F5 => self.rescan_last(),
                F if cmd => self.focus_search = true,
                _ if typing => {}
                Escape => {
                    if self.pop.take().is_some() {
                    } else if !self.search.is_empty() {
                        self.search.clear();
                        self.stale = true;
                    } else if self.kind.take().is_some() {
                        self.stale = true;
                    } else {
                        self.sel = None;
                        self.sel_multi.clear();
                    }
                }
                E if cmd => acts.push(Act::ExportCsv(self.zoom)),
                A if cmd => {
                    // everything in the list; opened folders keep their contents
                    self.sel_multi = self.rows.iter().filter_map(Item::id).collect();
                    self.sel = self.sel_multi.iter().next_back().copied();
                }
                O if cmd => acts.extend(self.sel.map(Act::Open)),
                T if cmd => acts.extend(self.sel.map(Act::Terminal)),
                Num1 | Num2 | Num3 | Num4 if !cmd => {
                    self.prefs.view = match key { Num1 => View::City, Num2 => View::Map, Num3 => View::Rings, _ => View::Grid };
                    self.pop = None;
                    self.save_prefs();
                }
                OpenBracket => self.fold(!self.prefs.shut),
                Backspace if self.zoom != 0 => acts.push(Act::Zoom(s.nodes[self.zoom as usize].parent)),
                Delete if !self.selection().is_empty() => acts.push(Act::AskDeleteSelected),
                Enter if ctx.memory(|m| m.focused().is_none()) => acts.extend(self.sel.map(Act::Zoom)),
                ArrowRight | ArrowLeft => {
                    let Some(id) = self.sel.filter(|i| (*i as usize) < s.nodes.len()) else { continue };
                    if key == ArrowRight && s.nodes[id as usize].is_dir {
                        self.stale |= self.open.insert(id);
                    } else if key == ArrowLeft {
                        if self.open.remove(&id) {
                            self.stale = true;
                        } else if s.nodes[id as usize].parent != 0 {
                            acts.push(Act::Select(s.nodes[id as usize].parent));
                        }
                    }
                }
                ArrowUp | ArrowDown => {
                    let ids: Vec<u32> = self.rows.iter().filter_map(Item::id).collect();
                    let at = self.sel.and_then(|x| ids.iter().position(|i| *i == x));
                    let next = match at {
                        None => 0,
                        Some(i) if key == ArrowUp => i.saturating_sub(1),
                        Some(i) => (i + 1).min(ids.len().saturating_sub(1)),
                    };
                    self.pop = None;
                    acts.extend(ids.get(next).map(|i| Act::Select(*i)));
                }
                _ => {}
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn node_menu(ui: &mut egui::Ui, t: &Theme, s: &Store, id: u32, many: usize, acts: &mut Vec<Act>) {
    if id as usize >= s.nodes.len() {
        return;
    }
    let n = &s.nodes[id as usize];
    ui.set_min_width(230.0);
    ui.set_max_width(330.0);
    ui.add(egui::Label::new(strong(s.name(id), 15.5, t.ink)).truncate());
    ui.label(text(fmt_bytes(n.size), 13.5, t.ink3));
    ui.separator();
    let mut item = |ui: &mut egui::Ui, label: String, c: Color32, act: Act| {
        if ui.add(egui::Button::new(text(label, 15.0, c)).frame(false).min_size(Vec2::new(ui.available_width(), 27.0))).clicked() {
            acts.push(act);
            ui.close_menu();
        }
    };
    if n.is_dir {
        item(ui, "Go inside".into(), t.ink, Act::Zoom(id));
    } else {
        item(ui, "Open".into(), t.ink, Act::Open(id));
        item(ui, "Go to its folder".into(), t.ink, Act::ZoomParent(id));
    }
    item(ui, "Show in file manager".into(), t.ink, Act::Reveal(id));
    item(ui, "Show in the folder list".into(), t.ink, Act::Locate(id));
    item(ui, "Open terminal here".into(), t.ink, Act::Terminal(id));
    item(ui, "Copy path".into(), t.ink, Act::CopyPath(id));
    if n.is_dir {
        item(ui, "Rescan this folder".into(), t.ink, Act::RescanFolder(id));
        item(ui, "Export this folder as CSV".into(), t.ink, Act::ExportCsv(id));
    }
    item(ui, "Properties".into(), t.ink, Act::Props(id));
    if many > 1 {
        ui.separator();
        item(ui, format!("Delete {many} selected items…"), t.danger, Act::AskDeleteSelected);
    } else if !scan::is_protected(s, id) {
        ui.separator();
        item(ui, "Delete…".into(), t.danger, Act::AskDelete(id));
    }
}

// ---------- entry ----------

pub fn run(core: Arc<Core>, initial: Option<ScanTarget>, takeover: Option<u32>) {
    match initial {
        Some(ScanTarget::Path(p)) if !p.is_dir() => {}
        Some(t) => start_scan(core.clone(), t),
        None => {}
    }
    let icon_bytes = include_bytes!("../assets/icon-256.png");
    let icon = image::load_from_memory(icon_bytes).ok().map(|i| {
        let rgba = i.to_rgba8();
        let (w, h) = rgba.dimensions();
        egui::IconData {
            rgba: rgba.into_raw(),
            width: w,
            height: h,
        }
    });
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1580.0, 980.0])
        .with_min_inner_size([900.0, 620.0])
        .with_maximized(true)
        .with_title("Diskhoji")
        .with_app_id("diskhoji");
    if let Some(ic) = icon {
        viewport = viewport.with_icon(Arc::new(ic));
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    let _ = eframe::run_native(
        "Diskhoji",
        options,
        Box::new(move |cc| Ok(Box::new(Native::new(cc, core, takeover)))),
    );
}
