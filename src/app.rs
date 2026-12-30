//! Main viewer application: window chrome, input handling and rendering.

use crate::archive;
use crate::bookmarks::Bookmarks;
use crate::cache::{Key as PageKey, PageCache};
use crate::cli::Cli;
use crate::config::{Config, ResampleFilter};
use crate::exifinfo::ImageInfo;
use crate::library::Library;
use egui::{ColorImage, Mesh, Pos2, Rect, TextureHandle, Vec2};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Instant;

mod control_bar;
mod dialogs;
mod file_ops;
mod frame;
mod input;
mod overlays;
mod reading;
mod session;
mod settings;
mod sidebar;
mod textures;
mod viewer;

pub const BAR_BUTTON_RADIUS: f32 = 8.0;
pub const BAR_BUTTON_SIZE: f32 = 30.0;
pub const BAR_ROUND_SIZE: f32 = 34.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZoomMode {
    Actual,
    FitWindow,
    FitWidth,
    FitHeight,
    ShrinkOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpreadMode {
    Single,
    LeftToRight,
    RightToLeft,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Dialog {
    None,
    Password { key: String, label: String, wrong: bool },
    ConfirmPermanentDelete,
    Rename,
    /// Edit the note of a bookmark; None = bookmark of the current page.
    BookmarkEdit { index: Option<usize> },
    BookmarksList,
    ImagePicker,
    Settings,
    BoundaryAsk { next: bool },
    OpenFolder { recursive: bool },
}

pub struct App {
    pub cfg: Config,
    pub cli: Cli,
    pub lib: Option<Library>,
    pub current: usize,
    pub cache: PageCache,
    pub textures: HashMap<TexKey, TexEntry>,
    pub tex_bytes: usize,
    pub tex_tick: u64,
    /// CPU-resampled textures (CatmullRom / Lanczos3) for the current view size.
    pub resampled: HashMap<PageKey, (TextureHandle, [usize; 2], ResampleFilter)>,
    pub resample_want: Option<(PageKey, [usize; 2], ResampleFilter, Instant)>,
    pub resample_busy: bool,
    pub resample_tx: Sender<ResampleResult>,
    pub resample_rx: Receiver<ResampleResult>,
    /// Inner page of a multi-page file (TIFF) for the current page.
    pub sub: usize,
    pub last_meshes: Vec<Mesh>,
    pub view_overflow: Vec2,
    pub align_top: bool,
    pub password_dismissed: HashSet<String>,
    pub last_pointer: Option<Pos2>,
    pub last_mouse_move: Instant,
    pub inbox: Option<crate::instance::Inbox>,
    pub temp_buf: String,
    pub repaint_hooked: bool,
    pub wheel_accum: f32,
    pub thumbs: HashMap<String, Option<TextureHandle>>,
    pub frame_idx: usize,
    pub anim_playing: bool,
    pub anim_last: Instant,
    pub zoom_mode: ZoomMode,
    pub zoom: f32,
    pub pan: Vec2,
    pub rotation: i32,
    pub flip_h: bool,
    pub flip_v: bool,
    pub spread: SpreadMode,
    pub slideshow: Option<f32>,
    pub slideshow_last: Instant,
    pub slideshow_random: bool,
    pub slideshow_loop: bool,
    pub auto_interval: f32,
    pub show_exif: bool,
    pub info: Option<ImageInfo>,
    /// Raw bytes read off the UI thread for the info panel.
    pub info_tx: Sender<(PageKey, Vec<u8>)>,
    pub info_rx: Receiver<(PageKey, Vec<u8>)>,
    pub info_pending: Option<PageKey>,
    pub dialog: Dialog,
    pub dialog_buf: String,
    pub status: String,
    pub status_until: Option<Instant>,
    pub alpha_enabled: bool,
    pub top_locked: bool,
    pub bottom_locked: bool,
    pub show_top: bool,
    pub show_bottom: bool,
    pub show_sidebar: bool,
    pub bookmarks: Bookmarks,
    pub pending_delete: Option<PathBuf>,
    pub window_fullscreen: bool,
    pub always_on_top: bool,
    pub show_help: bool,
    pub clipboard_text: Option<String>,
    pub settings_tab: usize,
    pub slider_hover: Option<usize>,
    pub sidebar_scroll_to: Option<usize>,
    pub rng: u64,
    pub hover_tip: Option<(Rect, String)>,
    pub started_at: Instant,
}

/// Texture cache key: page key, animation frame.
pub type TexKey = (PageKey, usize);

pub struct TexEntry {
    pub tex: TextureHandle,
    pub version: u64,
    pub bytes: usize,
    pub last_used: u64,
}

pub struct ResampleResult {
    pub key: PageKey,
    pub size: [usize; 2],
    pub resample: ResampleFilter,
    pub image: Option<ColorImage>,
}

pub const SLIDESHOW_MIN: f32 = 1.0;
pub const SLIDESHOW_MAX: f32 = 60.0;

impl App {
    pub fn new(mut cfg: Config, cli: Cli) -> Self {
        cfg.slideshow_interval = cfg.slideshow_interval.clamp(SLIDESHOW_MIN, SLIDESHOW_MAX);
        let auto_interval = cfg.slideshow_interval;
        let limit = cfg.cache_memory_mb.max(32) * 1024 * 1024;
        let ss = if cli.slideshow { Some(cli.slideshow_interval.unwrap_or(cfg.slideshow_interval).clamp(SLIDESHOW_MIN, SLIDESHOW_MAX)) } else { None };
        archive::set_temp_base(cfg.temp_dir.clone());
        archive::set_default_password(cli.password.clone());
        let (resample_tx, resample_rx) = channel();
        let (info_tx, info_rx) = channel();
        let mut app = Self {
            tex_bytes: 0,
            tex_tick: 0,
            resampled: HashMap::new(),
            resample_want: None,
            resample_busy: false,
            resample_tx,
            resample_rx,
            sub: 0,
            last_meshes: Vec::new(),
            view_overflow: Vec2::ZERO,
            align_top: false,
            password_dismissed: HashSet::new(),
            last_pointer: None,
            last_mouse_move: Instant::now(),
            inbox: None,
            temp_buf: cfg.temp_dir.as_ref().map(|p| p.to_string_lossy().to_string()).unwrap_or_default(),
            repaint_hooked: false,
            wheel_accum: 0.0,
            cache: PageCache::new(limit),
            cfg,
            cli,
            lib: None,
            current: 0,
            textures: HashMap::new(),
            thumbs: HashMap::new(),
            frame_idx: 0,
            anim_playing: true,
            anim_last: Instant::now(),
            zoom_mode: ZoomMode::FitWindow,
            zoom: 1.0,
            pan: Vec2::ZERO,
            rotation: 0,
            flip_h: false,
            flip_v: false,
            spread: SpreadMode::Single,
            slideshow: ss,
            slideshow_last: Instant::now(),
            slideshow_random: false,
            slideshow_loop: true,
            auto_interval,
            show_exif: false,
            info: None,
            info_tx,
            info_rx,
            info_pending: None,
            dialog: Dialog::None,
            dialog_buf: String::new(),
            status: String::new(),
            status_until: None,
            alpha_enabled: true,
            top_locked: false,
            bottom_locked: false,
            show_top: false,
            show_bottom: false,
            show_sidebar: false,
            bookmarks: Bookmarks::load(),
            pending_delete: None,
            window_fullscreen: false,
            always_on_top: false,
            show_help: false,
            clipboard_text: None,
            settings_tab: 0,
            slider_hover: None,
            sidebar_scroll_to: None,
            rng: 0x9E3779B97F4A7C15,
            hover_tip: None,
            started_at: Instant::now(),
        };
        app.slideshow_random = app.cfg.slideshow_random;
        app.slideshow_loop = app.cfg.slideshow_loop;
        app
    }
}
