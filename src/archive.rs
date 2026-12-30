//! Archive access.
//!
//! Regular archives are read entry by entry straight from the file. Formats that
//! need the whole archive decoded (solid 7z / RAR / EGG, compressed tarballs,
//! ZPAQ) are rejected with a hint to extract them first, since browsing them
//! would write the entire archive to disk. Nested archives are materialised into
//! a private temporary directory so every layer can be opened like a file.
//! All decoders are in-process; no external command is required.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use zip::read::ZipArchiveMetadata;

/// Separator between the layers of a nested entry name ("inner.zip" NEST_SEP "a.png").
pub const NEST_SEP: char = '\u{0}';

/// Reading a solid archive writes the whole archive to disk; ask the user to
/// extract it with an external tool and open the resulting folder instead.
const SOLID_HINT: &str = "Solid archive: browsing writes the whole archive to disk. Extract it first and open the folder.";

fn solid_hint() -> ArchiveError {
    ArchiveError::Failed(SOLID_HINT.into())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArchiveError {
    /// A layer needs a (different) password. key identifies the layer for the
    /// session password cache, label is shown to the user.
    Locked { key: String, label: String, wrong: bool },
    Failed(String),
}

impl std::fmt::Display for ArchiveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ArchiveError::Locked { wrong: true, .. } => write!(f, "wrong password"),
            ArchiveError::Locked { wrong: false, .. } => write!(f, "password required"),
            ArchiveError::Failed(s) => write!(f, "{s}"),
        }
    }
}

fn failed(e: impl std::fmt::Display) -> ArchiveError {
    ArchiveError::Failed(e.to_string())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Codec {
    Gzip,
    Zstd,
    Bzip2,
    Xz,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Zip,
    Tar,
    CompressedTar(Codec),
    SevenZip,
    Rar,
    /// LZH / LHA / CAB through unarc-rs.
    Unarc,
    /// A single zstd-compressed file.
    Zstd,
    Disc,
    Alz,
    Egg,
    Zpaq,
}

/// Archive extension of a path, including compound tarball suffixes such as "tar.gz".
pub fn archive_ext(path: &Path) -> String {
    let name = path.file_name().map(|s| s.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    archive_ext_of_name(&name)
}

pub fn archive_ext_of_name(name: &str) -> String {
    let name = name.rsplit(['/', '\\', NEST_SEP]).next().unwrap_or(name).to_ascii_lowercase();
    for c in ["tar.gz", "tar.zst", "tar.bz2", "tar.xz"] {
        if name.ends_with(&format!(".{c}")) {
            return c.to_string();
        }
    }
    match name.rfind('.') {
        Some(i) => name[i + 1..].to_string(),
        None => String::new(),
    }
}

fn kind_of(path: &Path) -> Result<Kind, ArchiveError> {
    Ok(match archive_ext(path).as_str() {
        "zip" | "zipx" | "cbz" => Kind::Zip,
        "tar" => Kind::Tar,
        "tgz" | "tar.gz" => Kind::CompressedTar(Codec::Gzip),
        "tzst" | "tar.zst" => Kind::CompressedTar(Codec::Zstd),
        "tbz" | "tbz2" | "tar.bz2" => Kind::CompressedTar(Codec::Bzip2),
        "txz" | "tar.xz" => Kind::CompressedTar(Codec::Xz),
        "7z" | "cb7" => Kind::SevenZip,
        "rar" | "cbr" => Kind::Rar,
        "lzh" | "lha" | "cab" => Kind::Unarc,
        "zst" | "zstd" => {
            if zstd_is_tar(path) {
                Kind::CompressedTar(Codec::Zstd)
            } else {
                Kind::Zstd
            }
        }
        "iso" | "udf" => Kind::Disc,
        "alz" => Kind::Alz,
        "egg" => Kind::Egg,
        "zpaq" => Kind::Zpaq,
        other => return Err(ArchiveError::Failed(format!("unsupported archive type: {other}"))),
    })
}

// ---------------------------------------------------------------------------
// Session state: temp directory, password cache, extraction slots.

#[derive(Default)]
struct Session {
    temp_base: Option<PathBuf>,
    dir: Option<PathBuf>,
    dirs: Vec<PathBuf>,
    counter: u64,
    passwords: HashMap<String, String>,
    default_password: Option<String>,
    slots: HashMap<String, Arc<Mutex<Option<PathBuf>>>>,
    /// Parsed central directories, shared by the decoding workers.
    zip_meta: HashMap<PathBuf, Arc<ZipArchiveMetadata>>,
}

fn session() -> &'static Mutex<Session> {
    static S: OnceLock<Mutex<Session>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(Session::default()))
}

fn lock_session() -> std::sync::MutexGuard<'static, Session> {
    session().lock().unwrap_or_else(|e| e.into_inner())
}

/// Set the base directory for temporary extraction (None = system temp dir).
/// Takes effect for extractions started afterwards.
pub fn set_temp_base(base: Option<PathBuf>) {
    let mut s = lock_session();
    let base = base.filter(|p| !p.as_os_str().is_empty());
    if s.temp_base != base {
        s.temp_base = base;
        s.dir = None;
    }
}

/// Password given on the command line; tried for every layer without a cached one.
pub fn set_default_password(pw: Option<String>) {
    lock_session().default_password = pw;
}

/// Cache a password for one archive layer for the rest of the session.
pub fn set_password(key: &str, pw: &str) {
    let mut s = lock_session();
    s.passwords.insert(key.to_string(), pw.to_string());
}

fn password_for(key: &str) -> Option<String> {
    let s = lock_session();
    s.passwords.get(key).cloned().or_else(|| s.default_password.clone())
}

/// Remove every temporary directory created by this session.
pub fn cleanup() {
    let dirs: Vec<PathBuf> = {
        let mut s = lock_session();
        s.dir = None;
        s.slots.clear();
        s.zip_meta.clear();
        std::mem::take(&mut s.dirs)
    };
    for d in dirs {
        let _ = std::fs::remove_dir_all(d);
    }
}

fn new_temp_dir() -> Result<PathBuf, ArchiveError> {
    let mut s = lock_session();
    if s.dir.is_none() {
        let base = s.temp_base.clone().unwrap_or_else(std::env::temp_dir);
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let dir = base.join(format!("peekly-{}-{:x}", std::process::id(), nanos));
        std::fs::create_dir_all(&dir).map_err(|e| ArchiveError::Failed(format!("cannot create temp dir {}: {e}", dir.display())))?;
        s.dirs.push(dir.clone());
        s.dir = Some(dir);
    }
    s.counter += 1;
    let d = s.dir.as_ref().unwrap().join(s.counter.to_string());
    std::fs::create_dir_all(&d).map_err(failed)?;
    Ok(d)
}

fn slot(kind: &str, key: &str) -> Arc<Mutex<Option<PathBuf>>> {
    lock_session().slots.entry(format!("{kind}{NEST_SEP}{key}")).or_default().clone()
}

// ---------------------------------------------------------------------------
// Layers (top-level archive file or a materialised nested archive).

#[derive(Debug, Clone)]
struct Layer {
    path: PathBuf,
    key: String,
    label: String,
}

impl Layer {
    fn top(path: &Path) -> Self {
        Layer {
            path: path.to_path_buf(),
            key: path.to_string_lossy().to_string(),
            label: path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(),
        }
    }

    fn locked(&self) -> ArchiveError {
        ArchiveError::Locked { key: self.key.clone(), label: self.label.clone(), wrong: password_for(&self.key).is_some() }
    }

    /// Classify a library error message: password problems become Locked.
    fn classify(&self, msg: String, had_password: bool) -> ArchiveError {
        let l = msg.to_ascii_lowercase();
        let pw_hint = l.contains("password") || l.contains("passphrase") || l.contains("encrypt") || l.contains("decrypt");
        let corrupt_hint = l.contains("crc") || l.contains("checksum") || l.contains("corrupt") || l.contains("hmac");
        if pw_hint || (had_password && corrupt_hint) {
            self.locked()
        } else {
            ArchiveError::Failed(msg)
        }
    }
}

fn materialize(parent: &Layer, name: &str) -> Result<Layer, ArchiveError> {
    let key = format!("{}{NEST_SEP}{name}", parent.key);
    let label = format!("{}\\{}", parent.label, name.replace('/', "\\"));
    let slot = slot("n", &key);
    let mut g = slot.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(p) = g.as_ref() {
        return Ok(Layer { path: p.clone(), key, label });
    }
    let bytes = read_layer(parent, name)?;
    let dir = new_temp_dir()?;
    let base = name.rsplit(['/', '\\']).next().filter(|s| !s.is_empty()).unwrap_or("nested");
    let p = dir.join(base);
    std::fs::write(&p, bytes).map_err(failed)?;
    *g = Some(p.clone());
    Ok(Layer { path: p, key, label })
}

/// Resolve the layer that holds the last segment of a (possibly nested) entry name.
fn resolve(path: &Path, entry: &str) -> Result<(Layer, String), ArchiveError> {
    let mut segs: Vec<&str> = entry.split(NEST_SEP).collect();
    let last = segs.pop().unwrap_or_default().to_string();
    let mut layer = Layer::top(path);
    for s in segs {
        layer = materialize(&layer, s)?;
    }
    Ok((layer, last))
}

// ---------------------------------------------------------------------------
// Public API

pub struct Listing {
    /// Accepted entries (nested ones joined with NEST_SEP), unsorted.
    pub entries: Vec<String>,
    /// First layer that still needs a password, if any.
    pub locked: Option<ArchiveError>,
    /// Fatal error for the top-level archive.
    pub error: Option<String>,
}

/// List the accepted entries of an archive, descending into nested archives up to
/// max_levels layers. Entries of layers that need a password are skipped and the
/// first such layer is reported in Listing::locked.
pub fn list_entries(path: &Path, accept: &dyn Fn(&str) -> bool, is_archive: &dyn Fn(&str) -> bool, max_levels: usize) -> Listing {
    let mut out = Listing { entries: Vec::new(), locked: None, error: None };
    let top = Layer::top(path);
    match scan(&top, "", 1, max_levels.max(1), accept, is_archive, &mut out) {
        Ok(()) => {}
        Err(e @ ArchiveError::Locked { .. }) => out.locked = Some(e),
        Err(ArchiveError::Failed(s)) => out.error = Some(s),
    }
    out
}

fn scan(layer: &Layer, prefix: &str, depth: usize, max: usize, accept: &dyn Fn(&str) -> bool, is_archive: &dyn Fn(&str) -> bool, out: &mut Listing) -> Result<(), ArchiveError> {
    let (names, maybe_encrypted) = list_layer(layer)?;
    if maybe_encrypted {
        // Validate the cached password on the first accepted entry before showing pages.
        if let Some(first) = names.iter().find(|n| !is_metadata_entry(n) && (accept(n) || is_archive(n))) {
            if password_for(&layer.key).is_none() {
                return Err(layer.locked());
            }
            if let Err(e @ ArchiveError::Locked { .. }) = read_layer(layer, first) {
                return Err(e);
            }
        }
    }
    for n in names {
        if is_metadata_entry(&n) {
            continue;
        }
        if accept(&n) {
            out.entries.push(format!("{prefix}{n}"));
        } else if is_archive(&n) && depth < max {
            let inner_prefix = format!("{prefix}{n}{NEST_SEP}");
            match materialize(layer, &n).and_then(|inner| scan(&inner, &inner_prefix, depth + 1, max, accept, is_archive, out)) {
                Ok(()) => {}
                Err(e @ ArchiveError::Locked { .. }) => {
                    if out.locked.is_none() {
                        out.locked = Some(e);
                    }
                }
                Err(ArchiveError::Failed(_)) => {}
            }
        }
    }
    Ok(())
}

/// macOS resource-fork companions ("__MACOSX/", "._name") are not real images.
fn is_metadata_entry(name: &str) -> bool {
    let last = name.rsplit(['/', '\\']).next().unwrap_or(name);
    last.starts_with("._") || name.split(['/', '\\']).any(|p| p == "__MACOSX")
}

/// Read one (possibly nested) entry.
pub fn read_entry(path: &Path, entry: &str) -> Result<Vec<u8>, ArchiveError> {
    let (layer, name) = resolve(path, entry)?;
    read_layer(&layer, &name)
}

// ---------------------------------------------------------------------------
// Per-format listing / reading of a single layer.

/// Returns (entry names without directories, whether entries may be encrypted).
fn list_layer(layer: &Layer) -> Result<(Vec<String>, bool), ArchiveError> {
    let pw = password_for(&layer.key);
    match kind_of(&layer.path)? {
        Kind::Zip => list_zip(&layer.path),
        Kind::Tar => Ok((list_tar(&layer.path)?, false)),
        Kind::CompressedTar(_) => Err(solid_hint()),
        Kind::SevenZip => list_7z(layer, pw.as_deref()),
        Kind::Rar => list_rar(layer, pw.as_deref()),
        Kind::Unarc => list_unarc(layer),
        Kind::Zstd => Ok((vec![zstd_entry_name(&layer.path)], false)),
        Kind::Disc => Ok((list_disc(&layer.path)?, false)),
        Kind::Alz => {
            let a = unalz::AlzArchive::open(&layer.path).map_err(|e| layer.classify(e.to_string(), pw.is_some()))?;
            let names = a.entries().iter().filter(|e| !e.is_directory()).map(|e| e.file_name.clone()).collect();
            Ok((names, a.is_encrypted()))
        }
        Kind::Egg => {
            let a = unegg::EggArchive::open_path(&layer.path).map_err(|e| layer.classify(e.to_string(), pw.is_some()))?;
            if a.is_solid() {
                return Err(solid_hint());
            }
            let names = a.entries().iter().filter(|e| !e.is_directory()).map(|e| e.file_name.clone()).collect();
            Ok((names, a.is_encrypted()))
        }
        Kind::Zpaq => Err(solid_hint()),
    }
}

fn read_layer(layer: &Layer, name: &str) -> Result<Vec<u8>, ArchiveError> {
    let pw = password_for(&layer.key);
    match kind_of(&layer.path)? {
        Kind::Zip => read_zip(layer, name, pw.as_deref()),
        Kind::Tar => read_tar(&layer.path, name),
        Kind::CompressedTar(_) => Err(solid_hint()),
        Kind::SevenZip => read_7z(layer, name, pw.as_deref()),
        Kind::Rar => read_rar(layer, name, pw.as_deref()),
        Kind::Unarc => read_unarc(layer, name),
        Kind::Zstd => decode_zstd_file(&layer.path),
        Kind::Disc => read_disc(&layer.path, name),
        Kind::Alz => {
            let mut a = unalz::AlzArchive::open(&layer.path).map_err(failed)?;
            let idx = a.entries().iter().position(|e| e.file_name == name).ok_or_else(|| not_found(name))?;
            if a.entries()[idx].is_encrypted() && pw.is_none() {
                return Err(layer.locked());
            }
            a.read_entry(idx, pw.as_deref()).map_err(|e| match e {
                unalz::AlzError::PasswordNotSet | unalz::AlzError::InvalidPassword => layer.locked(),
                other => layer.classify(other.to_string(), pw.is_some()),
            })
        }
        Kind::Egg => read_egg(layer, name, pw.as_deref()),
        Kind::Zpaq => Err(solid_hint()),
    }
}

fn not_found(name: &str) -> ArchiveError {
    ArchiveError::Failed(format!("entry not found: {name}"))
}

// ---- zip ----

/// Parse the central directory once and share it with every reader. Each reader
/// keeps its own file handle, as intended by zip's unsafe_new_with_metadata.
fn zip_metadata(path: &Path) -> Result<Arc<ZipArchiveMetadata>, ArchiveError> {
    if let Some(m) = lock_session().zip_meta.get(path).cloned() {
        return Ok(m);
    }
    let za = zip::ZipArchive::new(std::fs::File::open(path).map_err(failed)?).map_err(failed)?;
    let m = za.metadata();
    lock_session().zip_meta.insert(path.to_path_buf(), m.clone());
    Ok(m)
}

fn zip_archive(path: &Path) -> Result<zip::ZipArchive<std::fs::File>, ArchiveError> {
    let m = zip_metadata(path)?;
    let file = std::fs::File::open(path).map_err(failed)?;
    Ok(unsafe { zip::ZipArchive::unsafe_new_with_metadata(file, m) })
}

fn list_zip(path: &Path) -> Result<(Vec<String>, bool), ArchiveError> {
    let mut za = zip_archive(path)?;
    let mut out = Vec::new();
    let mut encrypted = false;
    for i in 0..za.len() {
        let f = za.by_index_raw(i).map_err(failed)?;
        if f.is_dir() {
            continue;
        }
        encrypted |= f.encrypted();
        out.push(f.name().map(|n| n.to_string()).unwrap_or_default());
    }
    Ok((out, encrypted))
}

fn read_zip(layer: &Layer, name: &str, password: Option<&str>) -> Result<Vec<u8>, ArchiveError> {
    let mut za = zip_archive(&layer.path)?;
    let idx = za.index_for_name(name).ok_or_else(|| not_found(name))?;
    let encrypted = za.by_index_raw(idx).map(|f| f.encrypted()).unwrap_or(false);
    let mut entry = if encrypted {
        let Some(pw) = password else { return Err(layer.locked()) };
        za.by_index_decrypt(idx, pw.as_bytes()).map_err(|e| match e {
            zip::result::ZipError::InvalidPassword => layer.locked(),
            other => layer.classify(other.to_string(), true),
        })?
    } else {
        za.by_index(idx).map_err(|e| layer.classify(e.to_string(), false))?
    };
    let mut out = Vec::new();
    entry.read_to_end(&mut out).map_err(|e| layer.classify(e.to_string(), encrypted))?;
    Ok(out)
}

// ---- tar ----

fn list_tar(path: &Path) -> Result<Vec<String>, ArchiveError> {
    let file = std::fs::File::open(path).map_err(failed)?;
    let mut ar = tar::Archive::new(file);
    let mut out = Vec::new();
    for e in ar.entries().map_err(failed)? {
        let e = e.map_err(failed)?;
        if !e.header().entry_type().is_file() {
            continue;
        }
        out.push(e.path().map_err(failed)?.to_string_lossy().to_string());
    }
    Ok(out)
}

fn read_tar(path: &Path, name: &str) -> Result<Vec<u8>, ArchiveError> {
    let file = std::fs::File::open(path).map_err(failed)?;
    let mut ar = tar::Archive::new(file);
    for e in ar.entries().map_err(failed)? {
        let mut e = e.map_err(failed)?;
        if e.path().map(|p| p.to_string_lossy() == name).unwrap_or(false) {
            let mut out = Vec::new();
            e.read_to_end(&mut out).map_err(failed)?;
            return Ok(out);
        }
    }
    Err(not_found(name))
}

fn decompressor(path: &Path, codec: Codec) -> Result<Box<dyn Read>, ArchiveError> {
    let file = std::io::BufReader::new(std::fs::File::open(path).map_err(failed)?);
    Ok(match codec {
        Codec::Gzip => Box::new(flate2::read::MultiGzDecoder::new(file)),
        Codec::Zstd => Box::new(ruzstd::decoding::StreamingDecoder::new(file).map_err(failed)?),
        Codec::Bzip2 => Box::new(bzip2::read::MultiBzDecoder::new(file)),
        Codec::Xz => Box::new(lzma_rust2::XzReader::new(file, true)),
    })
}

// ---- zstd ----

fn zstd_is_tar(path: &Path) -> bool {
    let Ok(mut r) = decompressor(path, Codec::Zstd) else { return false };
    let mut head = vec![0u8; 512];
    let mut got = 0;
    while got < head.len() {
        match r.read(&mut head[got..]) {
            Ok(0) | Err(_) => break,
            Ok(n) => got += n,
        }
    }
    got >= 262 && &head[257..262] == b"ustar"
}

fn decode_zstd_file(path: &Path) -> Result<Vec<u8>, ArchiveError> {
    let mut out = Vec::new();
    decompressor(path, Codec::Zstd)?.read_to_end(&mut out).map_err(failed)?;
    Ok(out)
}

/// Entry name for a single compressed file: the stem, with an image extension
/// appended from the content when the stem has none.
fn zstd_entry_name(path: &Path) -> String {
    let stem = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "data".into());
    if stem.contains('.') {
        return stem;
    }
    let ext = decode_zstd_file(path).ok().and_then(|b| image::guess_format(&b).ok()).and_then(|f| f.extensions_str().first().copied());
    match ext {
        Some(e) => format!("{stem}.{e}"),
        None => stem,
    }
}

// ---- 7z ----

fn list_7z(layer: &Layer, password: Option<&str>) -> Result<(Vec<String>, bool), ArchiveError> {
    let pw = sevenz_rust2::Password::from(password.unwrap_or(""));
    let archive = sevenz_rust2::Archive::open_with_password(&layer.path, &pw).map_err(|e| layer.classify(e.to_string(), password.is_some()))?;
    if archive.is_solid {
        return Err(solid_hint());
    }
    // AES-256 + SHA-256 coder id.
    const AES: [u8; 4] = [0x06, 0xF1, 0x07, 0x01];
    let encrypted = archive.blocks.iter().any(|b| b.coders.iter().any(|c| c.encoder_method_id() == AES));
    let names = archive.files.iter().filter(|e| !e.is_directory() && e.has_stream()).map(|e| e.name.clone()).collect();
    Ok((names, encrypted))
}

fn read_7z(layer: &Layer, name: &str, password: Option<&str>) -> Result<Vec<u8>, ArchiveError> {
    let pw = sevenz_rust2::Password::from(password.unwrap_or(""));
    let mut reader = sevenz_rust2::ArchiveReader::open(&layer.path, pw).map_err(|e| layer.classify(e.to_string(), password.is_some()))?;
    let mut result: Option<Vec<u8>> = None;
    reader
        .for_each_entries(|entry, r| {
            if entry.name == name {
                let mut buf = Vec::with_capacity(entry.size as usize);
                r.read_to_end(&mut buf)?;
                result = Some(buf);
                Ok(false)
            } else {
                Ok(true)
            }
        })
        .map_err(|e| layer.classify(e.to_string(), password.is_some()))?;
    result.ok_or_else(|| not_found(name))
}

// ---- rar ----

fn open_rar(layer: &Layer, password: Option<&str>) -> Result<rars::Archive, ArchiveError> {
    let opts = match password {
        Some(p) => rars::ArchiveReadOptions::with_password(p.as_bytes()),
        None => rars::ArchiveReadOptions::new(),
    };
    rars::ArchiveReader::read_path_with_options(&layer.path, opts).map_err(|e| rar_err(layer, e, password.is_some()))
}

fn rar_err(layer: &Layer, e: rars::Error, had_pw: bool) -> ArchiveError {
    match e {
        rars::Error::NeedPassword | rars::Error::WrongPasswordOrCorruptData => layer.locked(),
        other => layer.classify(other.to_string(), had_pw),
    }
}

fn list_rar(layer: &Layer, password: Option<&str>) -> Result<(Vec<String>, bool), ArchiveError> {
    let a = open_rar(layer, password)?;
    if a.is_solid() {
        return Err(solid_hint());
    }
    let mut encrypted = false;
    let mut names = Vec::new();
    for m in a.members() {
        if m.meta.is_directory || m.meta.is_redirection {
            continue;
        }
        encrypted |= m.meta.is_encrypted;
        names.push(m.meta.name_lossy());
    }
    Ok((names, encrypted))
}

fn read_rar(layer: &Layer, name: &str, password: Option<&str>) -> Result<Vec<u8>, ArchiveError> {
    let a = open_rar(layer, password)?;
    let pw = password.map(|p| p.as_bytes());
    let idx = a.members().position(|m| !m.meta.is_directory && m.meta.name_lossy() == name).ok_or_else(|| not_found(name))?;
    a.read_member_at(idx, pw).map_err(|e| rar_err(layer, e, password.is_some()))?.ok_or_else(|| not_found(name))
}

// ---- lzh / lha / cab ----

fn list_unarc(layer: &Layer) -> Result<(Vec<String>, bool), ArchiveError> {
    let mut a = unarc_rs::unified::ArchiveFormat::open_path(&layer.path).map_err(failed)?;
    let entries = a.entries().map_err(failed)?;
    Ok((entries.iter().filter(|e| !e.is_directory()).map(|e| e.name().to_string()).collect(), false))
}

fn read_unarc(layer: &Layer, name: &str) -> Result<Vec<u8>, ArchiveError> {
    let mut a = unarc_rs::unified::ArchiveFormat::open_path(&layer.path).map_err(failed)?;
    while let Some(e) = a.next_entry().map_err(failed)? {
        if e.name() == name {
            return a.read(&e).map_err(failed);
        }
        a.skip(&e).map_err(failed)?;
    }
    Err(not_found(name))
}

// ---- iso / udf ----

fn disc_names<F: hadris_fs::sync::FileSystem>(vol: &hadris_fs::sync::Volume<F>, dir: &str, out: &mut Vec<String>, depth: usize) {
    if depth > 64 {
        return;
    }
    let Ok(rd) = vol.read_dir(dir) else { return };
    for item in rd.flatten() {
        let name = String::from_utf8_lossy(item.name().as_bytes()).to_string();
        if name == "." || name == ".." {
            continue;
        }
        let full = if dir == "/" { format!("/{name}") } else { format!("{dir}/{name}") };
        match item.file_type() {
            hadris_fs::FileType::Dir => disc_names(vol, &full, out, depth + 1),
            hadris_fs::FileType::File => out.push(full.trim_start_matches('/').to_string()),
            _ => {}
        }
    }
}

fn list_disc(path: &Path) -> Result<Vec<String>, ArchiveError> {
    let mut out = Vec::new();
    let udf_first = archive_ext(path) == "udf";
    let try_iso = |out: &mut Vec<String>| -> bool {
        let Ok(dev) = hadris_storage::host::FileDevice::open(path) else { return false };
        let Ok(fs) = hadris_iso::sync::IsoFs::mount(dev, hadris_fs::MountOptions::new()) else { return false };
        disc_names(&hadris_fs::sync::Volume::new(fs), "/", out, 0);
        true
    };
    let try_udf = |out: &mut Vec<String>| -> bool {
        let Ok(dev) = hadris_storage::host::FileDevice::open(path) else { return false };
        let Ok(fs) = hadris_udf::sync::UdfFs::mount(dev, hadris_fs::MountOptions::new()) else { return false };
        disc_names(&hadris_fs::sync::Volume::new(fs), "/", out, 0);
        true
    };
    // DVD / Blu-ray images are often UDF bridge discs whose ISO 9660 tree is empty.
    let ok = if udf_first {
        try_udf(&mut out) || try_iso(&mut out)
    } else {
        (try_iso(&mut out) && !out.is_empty()) || try_udf(&mut out)
    };
    if ok { Ok(out) } else { Err(ArchiveError::Failed("not a readable ISO 9660 / UDF image".into())) }
}

fn read_disc(path: &Path, name: &str) -> Result<Vec<u8>, ArchiveError> {
    let p = format!("/{name}");
    let read = |vol_open: &dyn Fn() -> Option<Vec<u8>>| vol_open();
    let iso = || -> Option<Vec<u8>> {
        let dev = hadris_storage::host::FileDevice::open(path).ok()?;
        let vol = hadris_fs::sync::Volume::new(hadris_iso::sync::IsoFs::mount(dev, hadris_fs::MountOptions::new()).ok()?);
        let mut f = vol.open(&p, hadris_fs::OpenOptions::new().read()).ok()?;
        let mut buf = Vec::new();
        f.read_to_end(&mut buf).ok()?;
        Some(buf)
    };
    let udf = || -> Option<Vec<u8>> {
        let dev = hadris_storage::host::FileDevice::open(path).ok()?;
        let vol = hadris_fs::sync::Volume::new(hadris_udf::sync::UdfFs::mount(dev, hadris_fs::MountOptions::new()).ok()?);
        let mut f = vol.open(&p, hadris_fs::OpenOptions::new().read()).ok()?;
        let mut buf = Vec::new();
        f.read_to_end(&mut buf).ok()?;
        Some(buf)
    };
    read(&iso).or_else(|| read(&udf)).ok_or_else(|| not_found(name))
}

// ---- egg ----

fn read_egg(layer: &Layer, name: &str, password: Option<&str>) -> Result<Vec<u8>, ArchiveError> {
    let map_err = |e: unegg::EggError| match e {
        unegg::EggError::PasswordNotSet | unegg::EggError::InvalidPassword => layer.locked(),
        other => layer.classify(other.to_string(), password.is_some()),
    };
    let mut a = unegg::EggArchive::open_path(&layer.path).map_err(map_err)?;
    if a.is_encrypted() && password.is_none() {
        return Err(layer.locked());
    }
    let idx = a.entries().iter().position(|e| e.file_name == name).ok_or_else(|| not_found(name))?;
    a.read_entry(idx, password).map_err(map_err)
}

