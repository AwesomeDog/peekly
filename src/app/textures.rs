//! GPU texture cache, resampling, thumbnails and look-ahead uploads.

use super::*;
use crate::cache::Key as PageKey;
use crate::config::ResampleFilter;
use egui::{Color32, ColorImage, Context, TextureHandle, TextureOptions};
use std::time::{Duration, Instant};

impl App {
    pub(crate) fn gpu_budget(&self) -> usize {
        self.cfg.cache_memory_mb.max(32) * 1024 * 1024
    }

    pub(crate) fn background_color(&self) -> Color32 {
        let [r, g, b, a] = self.cfg.background_color;
        Color32::from_rgba_unmultiplied(r, g, b, a)
    }

    pub(crate) fn control_bar_color(&self) -> Color32 {
        let [r, g, b, a] = self.cfg.control_bar_color;
        Color32::from_rgba_unmultiplied(r, g, b, a)
    }

    pub(crate) fn ensure_texture(&mut self, ctx: &Context, key: PageKey, frame_idx: usize) -> Option<TextureHandle> {
        let lp = self.cache.get(key)?;
        let fi = frame_idx.min(lp.decoded.frames.len().saturating_sub(1));
        let tkey = (key, fi);
        let version = std::sync::Arc::as_ptr(&lp) as u64;
        let tick = self.tex_tick;
        if let Some(e) = self.textures.get_mut(&tkey) {
            if e.version == version {
                e.last_used = tick;
                return Some(e.tex.clone());
            }
        }
        let frame = &lp.decoded.frames[fi];
        let img = ColorImage::from_rgba_unmultiplied([frame.width as usize, frame.height as usize], &frame.rgba);
        let f = self.tex_filter();
        let opts = TextureOptions { magnification: f, minification: f, ..Default::default() };
        let tex = ctx.load_texture(format!("page_{}_{}_{fi}", key.0, key.1), img, opts);
        let bytes = frame.rgba.len();
        if let Some(old) = self.textures.insert(tkey, TexEntry { tex: tex.clone(), version, bytes, last_used: tick }) {
            self.tex_bytes = self.tex_bytes.saturating_sub(old.bytes);
        }
        self.tex_bytes += bytes;
        Some(tex)
    }

    /// Keep GPU textures within the memory budget: drop the least recently used ones
    /// that were not drawn this frame, and everything far away from the current page.
    pub(crate) fn evict_textures(&mut self) {
        let tick = self.tex_tick;
        let far: Vec<TexKey> = self.textures.keys().filter(|k| !self.window_contains(k.0 .0)).copied().collect();
        for k in far {
            if let Some(e) = self.textures.remove(&k) {
                self.tex_bytes = self.tex_bytes.saturating_sub(e.bytes);
            }
        }
        let budget = self.gpu_budget();
        while self.tex_bytes > budget {
            let Some(k) = self.textures.iter().filter(|(_, e)| e.last_used < tick).min_by_key(|(_, e)| e.last_used).map(|(k, _)| *k) else { break };
            if let Some(e) = self.textures.remove(&k) {
                self.tex_bytes = self.tex_bytes.saturating_sub(e.bytes);
            }
        }
        let current = self.current;
        self.resampled.retain(|k, _| k.0 + 1 >= current && k.0 <= current + 1);
        if self.thumbs.len() > 64 {
            self.thumbs.clear();
        }
    }

    /// GPU sampling filter. Nearest keeps pixel art crisp; every other choice samples
    /// bilinearly on the GPU, CatmullRom / Lanczos3 additionally get a CPU-resampled
    /// texture at the exact display size (see request_resample).
    pub(crate) fn tex_filter(&self) -> egui::TextureFilter {
        match self.cfg.resample_filter {
            ResampleFilter::Nearest => egui::TextureFilter::Nearest,
            ResampleFilter::Bilinear | ResampleFilter::CatmullRom | ResampleFilter::Lanczos3 => egui::TextureFilter::Linear,
        }
    }

    /// Texture to draw for a static page at target pixel size: the resampled one when
    /// ready, otherwise None (caller falls back to the GPU-filtered texture). Schedules
    /// a background resample once the size has been stable for a moment.
    pub(crate) fn resampled_texture(&mut self, ctx: &Context, key: PageKey, size: [usize; 2]) -> Option<TextureHandle> {
        let filter = self.cfg.resample_filter;
        if !matches!(filter, ResampleFilter::CatmullRom | ResampleFilter::Lanczos3) {
            return None;
        }
        let lp = self.cache.peek(key)?;
        if lp.decoded.frames.len() != 1 {
            return None;
        }
        let src = [lp.decoded.frames[0].width as usize, lp.decoded.frames[0].height as usize];
        // Only worth it when the size changes and the result stays reasonably small.
        if size == src || size[0] == 0 || size[1] == 0 || size[0] * size[1] > 24_000_000 {
            return None;
        }
        if let Some((tex, sz, rf)) = self.resampled.get(&key) {
            if *sz == size && *rf == filter {
                return Some(tex.clone());
            }
        }
        let now = Instant::now();
        match &self.resample_want {
            Some((k, sz, rf, since)) if *k == key && *sz == size && *rf == filter => {
                if !self.resample_busy && now.duration_since(*since) > Duration::from_millis(120) {
                    self.resample_busy = true;
                    let tx = self.resample_tx.clone();
                    let ctx2 = ctx.clone();
                    std::thread::spawn(move || {
                        let frame = &lp.decoded.frames[0];
                        let pixels = frame.rgba.clone();
                        let image = image::RgbaImage::from_raw(frame.width, frame.height, pixels).map(|img| {
                            let ft = if filter == ResampleFilter::Lanczos3 { image::imageops::FilterType::Lanczos3 } else { image::imageops::FilterType::CatmullRom };
                            let out = image::imageops::resize(&img, size[0] as u32, size[1] as u32, ft);
                            ColorImage::from_rgba_unmultiplied(size, out.as_raw())
                        });
                        let _ = tx.send(ResampleResult { key, size, resample: filter, image });
                        ctx2.request_repaint();
                    });
                } else {
                    ctx.request_repaint_after(Duration::from_millis(130));
                }
            }
            _ => {
                self.resample_want = Some((key, size, filter, now));
                ctx.request_repaint_after(Duration::from_millis(130));
            }
        }
        None
    }

    pub(crate) fn poll_resample(&mut self, ctx: &Context) {
        while let Ok(r) = self.resample_rx.try_recv() {
            self.resample_busy = false;
            let Some(img) = r.image else { continue };
            let opts = TextureOptions { magnification: egui::TextureFilter::Linear, minification: egui::TextureFilter::Linear, ..Default::default() };
            let tex = ctx.load_texture(format!("resampled_{}_{}", r.key.0, r.key.1), img, opts);
            self.resampled.insert(r.key, (tex, r.size, r.resample));
        }
    }

    /// Small cached thumbnail texture for the sidebar and the slider preview.
    pub(crate) fn thumb(&mut self, ctx: &Context, idx: usize, max_side: u32) -> Option<TextureHandle> {
        let key = format!("{idx}:{max_side}");
        if let Some(cached) = self.thumbs.get(&key) {
            return cached.clone();
        }
        let lp = self.cache.peek((idx, 0))?;
        let frame = &lp.decoded.frames[0];
        let (w, h) = (frame.width.max(1), frame.height.max(1));
        let pixels = &frame.rgba;
        let scale = (max_side as f32 / w as f32).min(max_side as f32 / h as f32).min(1.0);
        let tw = ((w as f32 * scale).round() as u32).max(1);
        let th = ((h as f32 * scale).round() as u32).max(1);
        let mut small = vec![0u8; (tw * th * 4) as usize];
        for y in 0..th {
            let sy = (y * h / th).min(h - 1);
            for x in 0..tw {
                let sx = (x * w / tw).min(w - 1);
                let si = ((sy * w + sx) * 4) as usize;
                let di = ((y * tw + x) * 4) as usize;
                small[di..di + 4].copy_from_slice(&pixels[si..si + 4]);
            }
        }
        let img = ColorImage::from_rgba_unmultiplied([tw as usize, th as usize], &small);
        let tex = ctx.load_texture(format!("thumb_{key}"), img, TextureOptions::LINEAR);
        self.thumbs.insert(key, Some(tex.clone()));
        Some(tex)
    }

    /// Upload decoded look-ahead pages to the GPU ahead of time (one per frame).
    pub(crate) fn preupload_neighbors(&mut self, ctx: &Context) {
        let n = self.cfg.look_ahead.max(1) + 1;
        let total = self.page_count();
        for d in 1..=n {
            let idx = self.current + d;
            if idx >= total {
                break;
            }
            let key = (idx, 0);
            if self.cache.peek(key).is_none() || self.textures.contains_key(&(key, 0)) {
                continue;
            }
            let _ = self.ensure_texture(ctx, key, 0);
            ctx.request_repaint();
            break;
        }
    }
}
