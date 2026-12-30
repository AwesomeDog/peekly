//! Page loading cache: background worker threads decode pages in priority order,
//! decoded pages live in an LRU pool bounded by a byte budget.

use crate::archive::{self, ArchiveError};
use crate::decode::{self, DecodedPage};
use crate::library::{Library, UnitKind};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex};

/// (page index, inner page of a multi-page file)
pub type Key = (usize, usize);

#[derive(Debug, Clone)]
pub enum LoadError {
    Locked(ArchiveError),
    Io(String),
    Decode(String),
}

impl std::fmt::Display for LoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LoadError::Locked(e) => write!(f, "{e}"),
            LoadError::Io(s) => write!(f, "IO error: {s}"),
            LoadError::Decode(s) => write!(f, "Decode error: {s}"),
        }
    }
}

pub struct LoadedPage {
    pub decoded: DecodedPage,
    pub approx_bytes: usize,
}

struct CacheInner {
    map: HashMap<Key, Arc<LoadedPage>>,
    lru: VecDeque<Key>,
    errors: HashMap<Key, LoadError>,
    total_bytes: usize,
    limit_bytes: usize,
    pinned: HashSet<Key>,
}

#[derive(Clone)]
struct Request {
    key: Key,
    generation: u64,
    path: PathBuf,
    is_archive: bool,
    entry: Option<String>,
    ext: String,
}

struct Queue {
    items: VecDeque<Request>,
    in_flight: HashSet<Key>,
    generation: u64,
    /// Keys still worth decoding; requests outside this window are stale.
    wanted: HashSet<Key>,
}

struct Response {
    key: Key,
    generation: u64,
    result: Result<LoadedPage, LoadError>,
}

type Waker = Arc<Mutex<Option<Box<dyn Fn() + Send + Sync>>>>;

pub struct PageCache {
    inner: Mutex<CacheInner>,
    queue: Arc<(Mutex<Queue>, Condvar)>,
    rx: Receiver<Response>,
    waker: Waker,
}

fn ext_of(entry: Option<&str>, path: &std::path::Path) -> String {
    match entry {
        Some(e) => crate::library::ext_of_name(e).to_ascii_lowercase(),
        None => decode::image_ext(path),
    }
}

fn load(req: &Request) -> Result<LoadedPage, LoadError> {
    let bytes: Vec<u8> = if req.is_archive {
        let entry = req.entry.as_deref().ok_or_else(|| LoadError::Decode("missing entry".into()))?;
        archive::read_entry(&req.path, entry).map_err(|e| match e {
            e @ ArchiveError::Locked { .. } => LoadError::Locked(e),
            ArchiveError::Failed(s) => LoadError::Io(s),
        })?
    } else {
        std::fs::read(&req.path).map_err(|e| LoadError::Io(e.to_string()))?
    };
    let decoded = decode::decode_page(&bytes, &req.ext, req.key.1).map_err(|e| LoadError::Decode(e.0))?;
    let approx = decoded.frames.iter().map(|f| f.rgba.len()).sum::<usize>() + 4096;
    Ok(LoadedPage { decoded, approx_bytes: approx })
}

fn worker(queue: Arc<(Mutex<Queue>, Condvar)>, tx: Sender<Response>, waker: Waker) {
    loop {
        let req = {
            let (lock, cv) = &*queue;
            let mut q = lock.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                if let Some(r) = q.items.pop_front() {
                    if !q.wanted.contains(&r.key) {
                        continue;
                    }
                    q.in_flight.insert(r.key);
                    break r;
                }
                q = cv.wait(q).unwrap_or_else(|e| e.into_inner());
            }
        };
        let result = load(&req);
        if tx.send(Response { key: req.key, generation: req.generation, result }).is_err() {
            return;
        }
        if let Some(w) = waker.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            w();
        }
    }
}

impl PageCache {
    pub fn new(limit_bytes: usize) -> Self {
        let (tx, rx) = channel::<Response>();
        let queue = Arc::new((Mutex::new(Queue { items: VecDeque::new(), in_flight: HashSet::new(), generation: 0, wanted: HashSet::new() }), Condvar::new()));
        let waker: Waker = Arc::new(Mutex::new(None));
        let n = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2).clamp(2, 6);
        for _ in 0..n {
            let (q, t, w) = (queue.clone(), tx.clone(), waker.clone());
            std::thread::spawn(move || worker(q, t, w));
        }
        Self {
            inner: Mutex::new(CacheInner { map: HashMap::new(), lru: VecDeque::new(), errors: HashMap::new(), total_bytes: 0, limit_bytes, pinned: HashSet::new() }),
            queue,
            rx,
            waker,
        }
    }

    /// Called from worker threads whenever a page finished decoding.
    pub fn set_waker(&self, f: impl Fn() + Send + Sync + 'static) {
        *self.waker.lock().unwrap_or_else(|e| e.into_inner()) = Some(Box::new(f));
    }

    fn inner(&self) -> std::sync::MutexGuard<'_, CacheInner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn set_limit(&self, bytes: usize) {
        let mut g = self.inner();
        g.limit_bytes = bytes;
        evict(&mut g);
    }

    /// Forget everything, including queued work (page indices are about to change).
    pub fn clear(&self) {
        {
            let mut g = self.inner();
            g.map.clear();
            g.lru.clear();
            g.errors.clear();
            g.pinned.clear();
            g.total_bytes = 0;
        }
        let (lock, _) = &*self.queue;
        let mut q = lock.lock().unwrap_or_else(|e| e.into_inner());
        q.items.clear();
        q.in_flight.clear();
        q.wanted.clear();
        q.generation += 1;
        drop(q);
        while self.rx.try_recv().is_ok() {}
    }

    pub fn clear_errors(&self) {
        self.inner().errors.clear();
    }

    pub fn poll(&self) -> bool {
        let mut any = false;
        while let Ok(resp) = self.rx.try_recv() {
            let (current_gen, wanted) = {
                let mut q = self.queue.0.lock().unwrap_or_else(|e| e.into_inner());
                q.in_flight.remove(&resp.key);
                (q.generation, q.wanted.contains(&resp.key))
            };
            if resp.generation != current_gen || !wanted {
                continue;
            }
            any = true;
            let mut g = self.inner();
            match resp.result {
                Ok(lp) => {
                    g.errors.remove(&resp.key);
                    let bytes = lp.approx_bytes;
                    if let Some(old) = g.map.insert(resp.key, Arc::new(lp)) {
                        g.total_bytes = g.total_bytes.saturating_sub(old.approx_bytes);
                    }
                    g.total_bytes += bytes;
                    if let Some(pos) = g.lru.iter().position(|&x| x == resp.key) {
                        g.lru.remove(pos);
                    }
                    g.lru.push_back(resp.key);
                    evict(&mut g);
                }
                Err(e) => {
                    g.errors.insert(resp.key, e);
                }
            }
        }
        any
    }

    pub fn get(&self, key: Key) -> Option<Arc<LoadedPage>> {
        let mut g = self.inner();
        let v = g.map.get(&key).cloned();
        if v.is_some() {
            if let Some(pos) = g.lru.iter().position(|&x| x == key) {
                g.lru.remove(pos);
            }
            g.lru.push_back(key);
        }
        v
    }

    /// Lookup without touching the LRU order.
    pub fn peek(&self, key: Key) -> Option<Arc<LoadedPage>> {
        self.inner().map.get(&key).cloned()
    }

    pub fn error(&self, key: Key) -> Option<LoadError> {
        self.inner().errors.get(&key).cloned()
    }

    pub fn is_pending(&self, key: Key) -> bool {
        let q = self.queue.0.lock().unwrap_or_else(|e| e.into_inner());
        q.in_flight.contains(&key) || q.items.iter().any(|r| r.key == key)
    }

    /// Replace the queued work with keys (highest priority first). Keys already
    /// cached, failed or in flight are skipped. The first keys are pinned in memory.
    pub fn schedule(&self, lib: &Library, keys: &[Key], pinned: usize) {
        let (done, errs): (HashSet<Key>, HashSet<Key>) = {
            let mut g = self.inner();
            g.pinned = keys.iter().take(pinned).copied().collect();
            (g.map.keys().copied().collect(), g.errors.keys().copied().collect())
        };
        let (lock, cv) = &*self.queue;
        let mut q = lock.lock().unwrap_or_else(|e| e.into_inner());
        q.items.clear();
        q.wanted = keys.iter().copied().collect();
        let generation = q.generation;
        for &key in keys {
            if done.contains(&key) || errs.contains(&key) || q.in_flight.contains(&key) {
                continue;
            }
            let Some(page) = lib.pages.get(key.0) else { continue };
            let unit = &lib.units[page.unit];
            let is_archive = matches!(unit.kind, UnitKind::Archive { .. });
            q.items.push_back(Request { key, generation, path: unit.path.clone(), is_archive, entry: page.entry.clone(), ext: ext_of(page.entry.as_deref(), &unit.path) });
        }
        cv.notify_all();
    }
}

fn evict(g: &mut CacheInner) {
    let mut i = 0;
    while g.total_bytes > g.limit_bytes && i < g.lru.len() {
        let key = g.lru[i];
        if g.pinned.contains(&key) {
            i += 1;
            continue;
        }
        g.lru.remove(i);
        if let Some(v) = g.map.remove(&key) {
            g.total_bytes = g.total_bytes.saturating_sub(v.approx_bytes);
        }
    }
}
