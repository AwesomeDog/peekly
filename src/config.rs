use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub boundary_folder_action: BoundaryAction,
    pub boundary_archive_action: BoundaryAction,
    pub single_instance: bool,
    pub temp_dir: Option<PathBuf>,
    pub transparent_background: TransparentBackground,
    pub custom_bg_color: [u8; 4],
    pub slideshow_interval: f32,
    pub slideshow_random: bool,
    pub slideshow_loop: bool,
    pub resample_filter: ResampleFilter,
    pub look_ahead: usize,
    pub max_levels: usize,
    pub double_page_cover_offset: bool,
    pub double_page_rtl: bool,
    pub exif_auto_orient: bool,
    pub cache_memory_mb: usize,
    pub zoom_step: f32,
    pub show_top_bar: bool,
    pub show_bottom_bar: bool,
    pub background_color: [u8; 4],
    pub control_bar_color: [u8; 4],
    pub use_realistic_appearance: bool,
    pub use_left_key_to_go_next_when_single: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BoundaryAction {
    Ask,
    Loop,
    NextUnit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransparentBackground {
    Checkerboard,
    White,
    Black,
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResampleFilter {
    Nearest,
    Bilinear,
    CatmullRom,
    Lanczos3,
}

pub const IMAGE_EXTS: &[&str] = &[
    "jpg", "jpeg", "jpe", "jfif", "png", "apng", "gif", "bmp", "webp", "tif", "tiff", "tga", "psd",
    "ico", "avif", "heic", "heif", "jxl", "cr2", "cr3", "nef", "arw", "dng", "raf", "orf", "rw2",
    "pef", "srw",
];

pub const ARCHIVE_EXTS: &[&str] = &[
    "zip", "rar", "7z", "lzh", "lha", "tar", "cbr", "cbz", "cb7", "alz", "egg", "cab", "tgz", "tar.gz",
    "tar.zst", "tzst", "tar.bz2", "tbz2", "tar.xz", "txz", "iso", "udf", "zpaq", "zipx", "zst", "zstd",
];

impl Default for Config {
    fn default() -> Self {
        Self {
            boundary_folder_action: BoundaryAction::NextUnit,
            boundary_archive_action: BoundaryAction::Loop,
            single_instance: false,
            temp_dir: None,
            transparent_background: TransparentBackground::Checkerboard,
            custom_bg_color: [40, 40, 40, 255],
            slideshow_interval: 3.0,
            slideshow_random: false,
            slideshow_loop: true,
            resample_filter: ResampleFilter::CatmullRom,
            look_ahead: 4,
            max_levels: 64,
            double_page_cover_offset: false,
            double_page_rtl: false,
            exif_auto_orient: true,
            cache_memory_mb: 512,
            zoom_step: 1.25,
            show_top_bar: true,
            show_bottom_bar: true,
            background_color: [0, 0, 0, 255],
            control_bar_color: [0, 0, 0, 153],
            use_realistic_appearance: false,
            use_left_key_to_go_next_when_single: true,
        }
    }
}

pub fn config_dir() -> PathBuf {
    if let Some(x) = std::env::var_os("XDG_CONFIG_HOME") {
        if !x.is_empty() {
            return PathBuf::from(x).join("peekly");
        }
    }
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    home.join(".config").join("peekly")
}

pub fn config_path() -> PathBuf {
    config_dir().join("config.yaml")
}

pub fn data_dir() -> PathBuf {
    if let Some(x) = std::env::var_os("XDG_DATA_HOME") {
        if !x.is_empty() {
            return PathBuf::from(x).join("peekly");
        }
    }
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    home.join(".local").join("share").join("peekly")
}

impl Config {
    pub fn load() -> Self {
        let p = config_path();
        match std::fs::read_to_string(&p) {
            Ok(s) => serde_yaml_ng::from_str(&s).unwrap_or_default(),
            Err(_) => {
                let c = Config::default();
                let _ = c.save();
                c
            }
        }
    }

    pub fn save(&self) -> std::io::Result<()> {
        let p = config_path();
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let s = serde_yaml_ng::to_string(self).map_err(|e| std::io::Error::other(e.to_string()))?;
        std::fs::write(p, s)
    }

    pub fn is_image_ext(&self, ext: &str) -> bool {
        !ext.is_empty() && IMAGE_EXTS.iter().any(|x| x.eq_ignore_ascii_case(ext))
    }

    /// ext may be a compound tarball suffix such as "tar.gz".
    pub fn is_archive_ext(&self, ext: &str) -> bool {
        !ext.is_empty() && ARCHIVE_EXTS.iter().any(|x| x.eq_ignore_ascii_case(ext))
    }
}