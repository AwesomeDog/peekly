//! Browsing model: top-level units (files / archive files) and a flat page list.

use crate::archive::{self, ArchiveError, NEST_SEP};
use crate::config::Config;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnitKind {
    /// Loose image file on disk. Multi-page files (TIFF) stay one page; their
    /// inner pages are browsed separately.
    File,
    /// Archive containing image entries, flattened (nested layers joined with NEST_SEP).
    Archive { entries: Vec<String> },
}

#[derive(Debug, Clone)]
pub struct Unit {
    pub path: PathBuf,
    pub kind: UnitKind,
    pub display_name: String,
    pub size: u64,
    pub modified: Option<SystemTime>,
    /// First archive layer that still needs a password.
    pub locked: Option<ArchiveError>,
    /// Listing error for the archive itself.
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Page {
    pub unit: usize,
    /// Display name of the entry (file name or archive entry path).
    pub name: String,
    /// Entry name inside the archive.
    pub entry: Option<String>,
    /// Full display path (archive\entry).
    pub display_path: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortKey {
    Name,
    Modified,
    Size,
    Type,
}

#[derive(Debug, Clone)]
pub struct Library {
    pub units: Vec<Unit>,
    pub pages: Vec<Page>,
    pub sort_key: SortKey,
    pub sort_desc: bool,
    /// Name of the root folder for display.
    pub root_label: String,
}

pub fn file_modified(p: &Path) -> Option<SystemTime> {
    std::fs::metadata(p).ok().and_then(|m| m.modified().ok())
}

pub fn file_size(p: &Path) -> u64 {
    std::fs::metadata(p).map(|m| m.len()).unwrap_or(0)
}

fn ext_lower(p: &Path) -> String {
    p.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default()
}

pub fn is_archive_path(p: &Path, cfg: &Config) -> bool {
    p.is_file() && cfg.is_archive_ext(&archive::archive_ext(p))
}

/// Human-readable form of a (possibly nested) entry name.
pub fn display_entry(entry: &str) -> String {
    entry.replace(NEST_SEP, "\\")
}

/// Build a library from CLI/UI paths.
/// - single file: scan its parent directory (non-recursive) and locate the file
/// - multiple files: only the provided files (in given order)
/// - folder: scan directory, optionally recursive
pub fn build(paths: &[PathBuf], recursive: bool, cfg: &Config) -> Result<(Library, usize), String> {
    let paths: Vec<PathBuf> = paths.iter().map(|p| std::fs::canonicalize(p).unwrap_or_else(|_| p.clone())).collect();
    if paths.is_empty() {
        return Err("no path given".into());
    }
    let mut lib = Library { units: Vec::new(), pages: Vec::new(), sort_key: SortKey::Name, sort_desc: false, root_label: String::new() };
    let mut locate: Option<PathBuf> = None;

    if paths.len() == 1 {
        let p = &paths[0];
        if p.is_dir() {
            lib.root_label = p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            let mut files = Vec::new();
            collect_dir(p, recursive, cfg, &mut files);
            sort_paths(&mut files);
            for f in files {
                add_unit(&mut lib, &f, cfg);
            }
        } else if p.is_file() {
            let parent = p.parent().map(|x| x.to_path_buf()).unwrap_or_else(|| PathBuf::from("."));
            lib.root_label = parent.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            if cfg.is_image_ext(&ext_lower(p)) {
                // Single image file: auto scan its parent folder
                let mut files = Vec::new();
                collect_dir(&parent, false, cfg, &mut files);
                sort_paths(&mut files);
                for f in files {
                    add_unit(&mut lib, &f, cfg);
                }
                locate = Some(p.clone());
            } else {
                add_unit(&mut lib, p, cfg);
            }
        }
    } else {
        // Multiple paths: only include passed files, folders are expanded in place
        let mut expanded: Vec<PathBuf> = Vec::new();
        for p in &paths {
            if p.is_dir() {
                let mut files = Vec::new();
                collect_dir(p, recursive, cfg, &mut files);
                sort_paths(&mut files);
                expanded.extend(files);
            } else if p.is_file() && (cfg.is_image_ext(&ext_lower(p)) || is_archive_path(p, cfg)) {
                expanded.push(p.clone());
            }
        }
        lib.root_label = "Multiple".into();
        for f in &expanded {
            add_unit(&mut lib, f, cfg);
        }
    }

    rebuild_pages(&mut lib);
    let idx = locate.and_then(|l| find_page_for_path(&lib, &l)).unwrap_or(0);
    Ok((lib, idx))
}

fn collect_dir(dir: &Path, recursive: bool, cfg: &Config, out: &mut Vec<PathBuf>) {
    let walker = walkdir::WalkDir::new(dir).min_depth(1).max_depth(if recursive { usize::MAX } else { 1 }).follow_links(false);
    for e in walker.into_iter().flatten() {
        if !e.file_type().is_file() {
            continue;
        }
        let p = e.path();
        if cfg.is_image_ext(&ext_lower(p)) || is_archive_path(p, cfg) {
            out.push(p.to_path_buf());
        }
    }
}

/// Default order: natural by full path, so recursive scans keep folders together.
fn sort_paths(files: &mut [PathBuf]) {
    files.sort_by(|a, b| natural_cmp(&a.to_string_lossy(), &b.to_string_lossy()));
}

/// Natural (numeric-aware) comparison for file names.
pub fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let (mut ai, mut bi) = (a.as_bytes(), b.as_bytes());
    loop {
        match (ai.first(), bi.first()) {
            (None, None) => return std::cmp::Ordering::Equal,
            (None, Some(_)) => return std::cmp::Ordering::Less,
            (Some(_), None) => return std::cmp::Ordering::Greater,
            (Some(x), Some(y)) => {
                if x.is_ascii_digit() && y.is_ascii_digit() {
                    let mut an = 0u128;
                    let mut bn = 0u128;
                    let mut ac = 0;
                    while ac < ai.len() && ai[ac].is_ascii_digit() {
                        an = an.saturating_mul(10).saturating_add((ai[ac] - b'0') as u128);
                        ac += 1;
                    }
                    let mut bc = 0;
                    while bc < bi.len() && bi[bc].is_ascii_digit() {
                        bn = bn.saturating_mul(10).saturating_add((bi[bc] - b'0') as u128);
                        bc += 1;
                    }
                    if an != bn {
                        return an.cmp(&bn);
                    }
                    ai = &ai[ac..];
                    bi = &bi[bc..];
                } else {
                    let xl = x.to_ascii_lowercase();
                    let yl = y.to_ascii_lowercase();
                    if xl != yl {
                        return xl.cmp(&yl);
                    }
                    if x != y {
                        return x.cmp(y);
                    }
                    ai = &ai[1..];
                    bi = &bi[1..];
                }
            }
        }
    }
}

fn add_unit(lib: &mut Library, path: &Path, cfg: &Config) {
    let name = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let mut unit = Unit { path: path.to_path_buf(), kind: UnitKind::File, display_name: name, size: file_size(path), modified: file_modified(path), locked: None, error: None };
    if is_archive_path(path, cfg) {
        scan_archive(&mut unit, cfg);
    }
    lib.units.push(unit);
}

/// (Re)list an archive unit, e.g. after a password was entered.
pub fn scan_archive(unit: &mut Unit, cfg: &Config) {
    let accept = |n: &str| cfg.is_image_ext(ext_of_name(n));
    let is_archive = |n: &str| cfg.is_archive_ext(&archive::archive_ext_of_name(n));
    let listing = archive::list_entries(&unit.path, &accept, &is_archive, cfg.max_levels);
    let mut entries = listing.entries;
    entries.sort_by(|a, b| natural_cmp(a, b));
    unit.kind = UnitKind::Archive { entries };
    unit.locked = listing.locked;
    unit.error = listing.error;
}

pub fn ext_of_name(name: &str) -> &str {
    let last = name.rsplit(['/', '\\', NEST_SEP]).next().unwrap_or(name);
    match last.rfind('.') {
        Some(i) => &last[i + 1..],
        None => "",
    }
}

pub fn rebuild_pages(lib: &mut Library) {
    lib.pages.clear();
    for (ui, unit) in lib.units.iter().enumerate() {
        match &unit.kind {
            UnitKind::File => {
                lib.pages.push(Page { unit: ui, name: unit.display_name.clone(), entry: None, display_path: unit.path.to_string_lossy().to_string() });
            }
            UnitKind::Archive { entries } => {
                for e in entries {
                    let shown = display_entry(e);
                    lib.pages.push(Page { unit: ui, name: shown.clone(), entry: Some(e.clone()), display_path: format!("{}\\{}", unit.display_name, shown) });
                }
            }
        }
    }
}

/// Re-sort units (and archive entries for name sorting), then rebuild the page list so
/// paging, Home and End follow the new order.
pub fn sort_pages(lib: &mut Library, key: SortKey, desc: bool) {
    lib.sort_key = key;
    lib.sort_desc = desc;
    lib.units.sort_by(|ua, ub| {
        let o = match key {
            SortKey::Name => natural_cmp(&ua.path.to_string_lossy(), &ub.path.to_string_lossy()),
            SortKey::Modified => ua.modified.cmp(&ub.modified),
            SortKey::Size => ua.size.cmp(&ub.size),
            SortKey::Type => ext_lower(&ua.path).cmp(&ext_lower(&ub.path)).then_with(|| natural_cmp(&ua.display_name, &ub.display_name)),
        };
        if desc { o.reverse() } else { o }
    });
    for u in &mut lib.units {
        if let UnitKind::Archive { entries } = &mut u.kind {
            entries.sort_by(|a, b| natural_cmp(a, b));
            if key == SortKey::Name && desc {
                entries.reverse();
            }
        }
    }
    rebuild_pages(lib);
}

pub fn find_page_for_path(lib: &Library, path: &Path) -> Option<usize> {
    let canon = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    lib.pages.iter().position(|p| {
        let u = &lib.units[p.unit];
        u.path == canon || u.path == path
    })
}

/// Find page index matching -select:{name} (or archive|entry with backslash separator).
pub fn find_page_for_select(lib: &Library, sel: &str) -> Option<usize> {
    lib.pages.iter().position(|p| {
        let u = &lib.units[p.unit];
        if p.display_path == sel || p.name == sel || u.display_name == sel || u.path.to_string_lossy() == sel {
            return true;
        }
        if let Some(e) = &p.entry {
            let shown = display_entry(e);
            for name in [e.as_str(), shown.as_str()] {
                if format!("{}|{}", u.path.to_string_lossy(), name) == sel || format!("{}|{}", u.display_name, name) == sel || format!("{}\\{}", u.display_name, name) == sel {
                    return true;
                }
            }
        }
        false
    })
}

/// Navigation container of a unit: the archive itself, or the folder of a loose file.
pub fn container_of(unit: &Unit) -> PathBuf {
    match unit.kind {
        UnitKind::Archive { .. } => unit.path.clone(),
        UnitKind::File => unit.path.parent().map(|p| p.to_path_buf()).unwrap_or_default(),
    }
}

/// Previous / next container inside the current list (first page of it).
pub fn sibling_in_list(lib: &Library, page_idx: usize, forward: bool) -> Option<usize> {
    let cur = container_of(&lib.units[lib.pages.get(page_idx)?.unit]);
    let mut firsts: Vec<(PathBuf, usize)> = Vec::new();
    for (i, p) in lib.pages.iter().enumerate() {
        let c = container_of(&lib.units[p.unit]);
        if firsts.last().map(|(l, _)| l != &c).unwrap_or(true) && !firsts.iter().any(|(l, _)| l == &c) {
            firsts.push((c, i));
        }
    }
    let pos = firsts.iter().position(|(c, _)| c == &cur)?;
    if forward { firsts.get(pos + 1).map(|x| x.1) } else { pos.checked_sub(1).map(|i| firsts[i].1) }
}

/// Previous / next sibling folder or archive of container in its parent directory,
/// skipping folders without browsable files.
pub fn sibling_on_disk(container: &Path, forward: bool, cfg: &Config) -> Option<PathBuf> {
    let parent = container.parent()?;
    let mut items: Vec<PathBuf> = std::fs::read_dir(parent)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir() || is_archive_path(p, cfg))
        .collect();
    items.sort_by(|a, b| natural_cmp(&a.file_name().unwrap_or_default().to_string_lossy(), &b.file_name().unwrap_or_default().to_string_lossy()));
    let pos = items.iter().position(|p| p == container)?;
    let candidates: Box<dyn Iterator<Item = &PathBuf>> = if forward { Box::new(items[pos + 1..].iter()) } else { Box::new(items[..pos].iter().rev()) };
    for c in candidates {
        if c.is_file() || dir_has_content(c, cfg) {
            return Some(c.clone());
        }
    }
    None
}

fn dir_has_content(dir: &Path, cfg: &Config) -> bool {
    std::fs::read_dir(dir)
        .map(|rd| rd.flatten().any(|e| {
            let p = e.path();
            p.is_file() && (cfg.is_image_ext(&ext_lower(&p)) || is_archive_path(&p, cfg))
        }))
        .unwrap_or(false)
}

pub fn first_page_of_unit(lib: &Library, unit_idx: usize) -> Option<usize> {
    lib.pages.iter().position(|p| p.unit == unit_idx)
}

pub fn last_page_of_unit(lib: &Library, unit_idx: usize) -> Option<usize> {
    lib.pages.iter().rposition(|p| p.unit == unit_idx)
}
