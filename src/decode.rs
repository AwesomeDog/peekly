//! Image decoding for all supported formats, producing RGBA frames.

use std::io::Cursor;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct Frame {
    pub rgba: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub delay_ms: u32,
}

#[derive(Debug, Clone)]
pub struct DecodedPage {
    pub frames: Vec<Frame>,
    pub width: u32,
    pub height: u32,
    pub has_alpha: bool,
    pub orientation: u16,
    pub is_animated: bool,
    pub page_count: usize,
}

#[derive(Debug, Clone)]
pub struct DecodeError(pub String);

impl std::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl From<image::ImageError> for DecodeError {
    fn from(e: image::ImageError) -> Self {
        DecodeError(e.to_string())
    }
}

pub fn image_ext(path: &Path) -> String {
    path.extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

pub fn decode_page(bytes: &[u8], ext: &str, page: usize) -> Result<DecodedPage, DecodeError> {
    let ext = ext.to_ascii_lowercase();
    let orientation = read_orientation(bytes).unwrap_or(1);

    if ext == "jxl" {
        return decode_jxl(bytes, orientation);
    }
    if ext == "psd" {
        return decode_psd(bytes, orientation);
    }
    if matches!(ext.as_str(), "heic" | "heif" | "avif") {
        return decode_heif(bytes);
    }
    if matches!(ext.as_str(), "cr2" | "cr3" | "nef" | "arw" | "dng" | "raf" | "orf" | "rw2" | "pef" | "srw") {
        return decode_raw(bytes, orientation);
    }
    if matches!(ext.as_str(), "tif" | "tiff") {
        return decode_tiff(bytes, page, orientation);
    }
    if matches!(ext.as_str(), "gif" | "webp" | "png" | "apng") {
        if let Ok(d) = decode_animated(bytes, &ext, orientation) {
            return Ok(d);
        }
    }

    let img = image::load_from_memory(bytes)?;
    Ok(static_page(img, orientation))
}

fn static_page(img: image::DynamicImage, orientation: u16) -> DecodedPage {
    let has_alpha = img.color().has_alpha();
    let rgba = img.to_rgba8();
    let w = rgba.width();
    let h = rgba.height();
    DecodedPage {
        frames: vec![Frame { rgba: rgba.into_raw(), width: w, height: h, delay_ms: 0 }],
        width: w,
        height: h,
        has_alpha,
        orientation,
        is_animated: false,
        page_count: 1,
    }
}

fn decode_animated(bytes: &[u8], ext: &str, orientation: u16) -> Result<DecodedPage, DecodeError> {
    use image::AnimationDecoder;
    let cursor = Cursor::new(bytes.to_vec());
    let frames: Vec<image::Frame> = match ext {
        "gif" => image::codecs::gif::GifDecoder::new(cursor)?.into_frames().collect_frames()?,
        "webp" => image::codecs::webp::WebPDecoder::new(cursor)?.into_frames().collect_frames()?,
        "png" | "apng" => {
            let dec = image::codecs::png::PngDecoder::new(cursor)?;
            if !dec.is_apng()? {
                return Err(DecodeError("not apng".into()));
            }
            dec.apng()?.into_frames().collect_frames()?
        }
        _ => return Err(DecodeError("unsupported".into())),
    };
    if frames.is_empty() {
        return Err(DecodeError("no frames".into()));
    }
    let animated = frames.len() > 1;
    let mut out = Vec::with_capacity(frames.len());
    let mut w = 0u32;
    let mut h = 0u32;
    for f in &frames {
        let buf = f.buffer();
        let (fw, fh) = buf.dimensions();
        w = w.max(fw);
        h = h.max(fh);
    }
    let mut has_alpha = false;
    for f in frames {
        let (num, den) = f.delay().numer_denom_ms();
        let delay = if den == 0 { 100 } else { ((num as f64 / den as f64) as u32).max(20) };
        let buf = f.into_buffer();
        if buf.pixels().any(|p| p.0[3] < 255) {
            has_alpha = true;
        }
        out.push(Frame { rgba: normalize_frame(buf, w, h), width: w, height: h, delay_ms: delay });
    }
    Ok(DecodedPage {
        frames: out,
        width: w,
        height: h,
        has_alpha,
        orientation,
        is_animated: animated,
        page_count: 1,
    })
}

fn normalize_frame(buf: image::RgbaImage, w: u32, h: u32) -> Vec<u8> {
    let (bw, bh) = buf.dimensions();
    if bw == w && bh == h {
        return buf.into_raw();
    }
    let mut out = vec![0u8; (w * h * 4) as usize];
    for y in 0..bh {
        let src = (y * bw * 4) as usize;
        let dst = (y * w * 4) as usize;
        let len = (bw * 4) as usize;
        out[dst..dst + len].copy_from_slice(&buf.as_raw()[src..src + len]);
    }
    out
}

fn decode_tiff(bytes: &[u8], page: usize, orientation: u16) -> Result<DecodedPage, DecodeError> {
    let mut cursor = Cursor::new(bytes);
    let mut dec = tiff::decoder::Decoder::new(&mut cursor).map_err(|e| DecodeError(e.to_string()))?;
    let mut found = false;
    // iterate pages
    let mut data = None;
    let mut color = None;
    let mut dims = None;
    let mut current = 0usize;
    loop {
        if current == page {
            dims = Some(dec.dimensions().map_err(|e| DecodeError(e.to_string()))?);
            color = Some(dec.colortype().map_err(|e| DecodeError(e.to_string()))?);
            data = Some(dec.read_image().map_err(|e| DecodeError(e.to_string()))?);
            found = true;
        }
        if !dec.more_images() {
            break;
        }
        dec.next_image().map_err(|e| DecodeError(e.to_string()))?;
        current += 1;
        if current > 4096 {
            break;
        }
    }
    if !found {
        return Err(DecodeError("tiff page out of range".into()));
    }
    let (w, h) = dims.ok_or_else(|| DecodeError("tiff dims".into()))?;
    let ct = color.ok_or_else(|| DecodeError("tiff color".into()))?;
    let raw = data.ok_or_else(|| DecodeError("tiff data".into()))?;
    let rgba = tiff_to_rgba(w, h, ct, raw)?;
    let buf = image::RgbaImage::from_raw(w, h, rgba).ok_or_else(|| DecodeError("tiff buffer".into()))?;
    let mut p = static_page(image::DynamicImage::ImageRgba8(buf), orientation);
    p.page_count = current + 1;
    Ok(p)
}

fn to_u8_samples(res: &tiff::decoder::DecodingResult) -> Vec<u8> {
    use tiff::decoder::DecodingResult as R;
    match res {
        R::U8(v) => v.clone(),
        R::U16(v) => v.iter().map(|&x| (x >> 8) as u8).collect(),
        R::U32(v) => v.iter().map(|&x| (x >> 24) as u8).collect(),
        R::U64(v) => v.iter().map(|&x| (x >> 56) as u8).collect(),
        R::I8(v) => v.iter().map(|&x| x as u8).collect(),
        R::I16(v) => v.iter().map(|&x| (x >> 8) as u8).collect(),
        R::F32(v) => v.iter().map(|&x| (x.clamp(0.0, 1.0) * 255.0) as u8).collect(),
        R::F64(v) => v.iter().map(|&x| (x.clamp(0.0, 1.0) * 255.0) as u8).collect(),
        _ => Vec::new(),
    }
}

fn tiff_to_rgba(w: u32, h: u32, ct: tiff::ColorType, res: tiff::decoder::DecodingResult) -> Result<Vec<u8>, DecodeError> {
    let s = to_u8_samples(&res);
    let n = (w * h) as usize;
    let mut out = vec![255u8; n * 4];
    match ct {
        tiff::ColorType::RGB(bits) if bits <= 8 => {
            if s.len() >= n * 3 {
                for i in 0..n {
                    out[i * 4] = s[i * 3];
                    out[i * 4 + 1] = s[i * 3 + 1];
                    out[i * 4 + 2] = s[i * 3 + 2];
                }
            }
        }
        tiff::ColorType::RGBA(_) => {
            if s.len() >= n * 4 {
                out.copy_from_slice(&s[..n * 4]);
            }
        }
        tiff::ColorType::Gray(_) => {
            if s.len() >= n {
                for i in 0..n {
                    let g = s[i];
                    out[i * 4] = g;
                    out[i * 4 + 1] = g;
                    out[i * 4 + 2] = g;
                }
            }
        }
        tiff::ColorType::GrayA(_) => {
            if s.len() >= n * 2 {
                for i in 0..n {
                    let g = s[i * 2];
                    out[i * 4] = g;
                    out[i * 4 + 1] = g;
                    out[i * 4 + 2] = g;
                    out[i * 4 + 3] = s[i * 2 + 1];
                }
            }
        }
        _ => return Err(DecodeError("unsupported tiff color type".into())),
    }
    Ok(out)
}

fn decode_jxl(bytes: &[u8], orientation: u16) -> Result<DecodedPage, DecodeError> {
    let cursor = Cursor::new(bytes);
    let dec = jxl_oxide::integration::JxlDecoder::new(cursor).map_err(|e| DecodeError(e.to_string()))?;
    let img = image::DynamicImage::from_decoder(dec).map_err(|e| DecodeError(e.to_string()))?;
    Ok(static_page(img, orientation))
}

/// HEIC / HEIF / AVIF through the pure-Rust heifer decoder. HEIF transforms
/// (irot / imir) are applied by the decoder, so EXIF orientation is not reapplied.
fn decode_heif(bytes: &[u8]) -> Result<DecodedPage, DecodeError> {
    let img = heifer::decode_srgb_rgba8(bytes, &heifer::Options::new()).map_err(|e| DecodeError(e.to_string()))?;
    let (w, h, has_alpha) = (img.width, img.height, img.has_alpha);
    let buf = image::RgbaImage::from_raw(w, h, img.data).ok_or_else(|| DecodeError("heif buffer size mismatch".into()))?;
    let mut p = static_page(image::DynamicImage::ImageRgba8(buf), 1);
    p.has_alpha = has_alpha;
    Ok(p)
}

fn decode_psd(bytes: &[u8], orientation: u16) -> Result<DecodedPage, DecodeError> {
    let psd = psd::Psd::from_bytes(bytes).map_err(|e| DecodeError(e.to_string()))?;
    let flat = psd.flatten_layers_rgba(&|_| true).map_err(|e| DecodeError(e.to_string()))?;
    let (w, h) = (psd.width(), psd.height());
    let buf = image::RgbaImage::from_raw(w, h, flat).ok_or_else(|| DecodeError("psd buffer size mismatch".into()))?;
    Ok(static_page(image::DynamicImage::ImageRgba8(buf), orientation))
}

fn decode_raw(bytes: &[u8], orientation: u16) -> Result<DecodedPage, DecodeError> {
    // Fast path: the largest embedded JPEG preview, when it is close to full size.
    if let Some(jpeg) = largest_embedded_jpeg(bytes, 1600) {
        if let Ok(img) = image::load_from_memory_with_format(jpeg, image::ImageFormat::Jpeg) {
            return Ok(static_page(img, orientation));
        }
    }
    match rawloader::decode(&mut Cursor::new(bytes)) {
        Ok(raw) => Ok(static_page(raw_image_to_dynamic(&raw)?, orientation)),
        Err(e) => {
            // Unsupported camera: fall back to any embedded preview.
            if let Some(jpeg) = largest_embedded_jpeg(bytes, 0) {
                if let Ok(img) = image::load_from_memory_with_format(jpeg, image::ImageFormat::Jpeg) {
                    return Ok(static_page(img, orientation));
                }
            }
            Err(DecodeError(format!("raw: {e}")))
        }
    }
}

/// Full-resolution decode of sensor data: black/white level scaling, bilinear CFA
/// demosaic, white balance and sRGB gamma.
fn raw_image_to_dynamic(raw: &rawloader::RawImage) -> Result<image::DynamicImage, DecodeError> {
    let (w, h) = (raw.width, raw.height);
    let n = w * h;
    let black = raw.blacklevels.map(|b| b as f32);
    let white = raw.whitelevels.map(|v| v as f32);
    let norm = |v: f32, c: usize| ((v - black[c]) / (white[c] - black[c]).max(1.0)).clamp(0.0, 1.0);
    let wb = {
        let c = raw.wb_coeffs;
        let g = if c[1].is_finite() && c[1] > 0.0 { c[1] } else { 1.0 };
        let f = |x: f32| if x.is_finite() && x > 0.0 { x / g } else { 1.0 };
        [f(c[0]), 1.0, f(c[2])]
    };
    let gamma = |v: f32| {
        let v = v.clamp(0.0, 1.0);
        let s = if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
        (s * 255.0 + 0.5) as u8
    };
    let mut rgb = vec![0u8; n * 3];
    match &raw.data {
        rawloader::RawImageData::Integer(v) if raw.cpp == 3 && v.len() >= n * 3 => {
            for i in 0..n {
                for c in 0..3 {
                    rgb[i * 3 + c] = gamma(norm(v[i * 3 + c] as f32, c) * wb[c]);
                }
            }
        }
        rawloader::RawImageData::Float(v) if raw.cpp == 3 && v.len() >= n * 3 => {
            for i in 0..n * 3 {
                rgb[i] = gamma(v[i] * wb[i % 3]);
            }
        }
        data => {
            let sample = |x: usize, y: usize| -> f32 {
                let i = y * w + x;
                match data {
                    rawloader::RawImageData::Integer(v) => v.get(i).copied().unwrap_or(0) as f32,
                    rawloader::RawImageData::Float(v) => v.get(i).copied().unwrap_or(0.0),
                }
            };
            if raw.cpp != 1 {
                return Err(DecodeError("raw: unsupported sample layout".into()));
            }
            let is_float = matches!(data, rawloader::RawImageData::Float(_));
            // CFA color index per pixel: 0 = R, 1 = G, 2 = B (3 = second green / emerald -> G).
            let color = |x: usize, y: usize| -> usize {
                match raw.cfa.color_at(y, x) {
                    0 => 0,
                    2 => 2,
                    _ => 1,
                }
            };
            let value = |x: usize, y: usize, c: usize| -> f32 {
                let s = sample(x, y);
                if is_float { s } else { norm(s, c) }
            };
            for y in 0..h {
                for x in 0..w {
                    let mut sum = [0f32; 3];
                    let mut cnt = [0u32; 3];
                    let own = color(x, y);
                    sum[own] = value(x, y, own);
                    cnt[own] = 1;
                    for dy in -1i32..=1 {
                        for dx in -1i32..=1 {
                            if dx == 0 && dy == 0 {
                                continue;
                            }
                            let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                            if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 {
                                continue;
                            }
                            let c = color(nx as usize, ny as usize);
                            if c == own {
                                continue;
                            }
                            sum[c] += value(nx as usize, ny as usize, c);
                            cnt[c] += 1;
                        }
                    }
                    let o = (y * w + x) * 3;
                    for c in 0..3 {
                        let v = if cnt[c] > 0 { sum[c] / cnt[c] as f32 } else { 0.0 };
                        rgb[o + c] = gamma(v * wb[c]);
                    }
                }
            }
        }
    }
    let full = image::RgbImage::from_raw(w as u32, h as u32, rgb).ok_or_else(|| DecodeError("raw buffer".into()))?;
    // Apply the sensor crop (top, right, bottom, left) when present.
    let [ct, cr, cb, cl] = raw.crops;
    let img = image::DynamicImage::ImageRgb8(full);
    if ct + cb < h && cl + cr < w && (ct | cr | cb | cl) != 0 {
        Ok(img.crop_imm(cl as u32, ct as u32, (w - cl - cr) as u32, (h - ct - cb) as u32))
    } else {
        Ok(img)
    }
}

/// Largest JPEG stream embedded in a RAW container whose long side is at least min_side.
fn largest_embedded_jpeg(bytes: &[u8], min_side: u32) -> Option<&[u8]> {
    let mut best: Option<(u64, &[u8])> = None;
    let mut i = 0usize;
    let mut tried = 0;
    while i + 3 < bytes.len() && tried < 64 {
        if bytes[i] == 0xFF && bytes[i + 1] == 0xD8 && bytes[i + 2] == 0xFF {
            tried += 1;
            let slice = &bytes[i..];
            let dims = image::ImageReader::with_format(Cursor::new(slice), image::ImageFormat::Jpeg).into_dimensions().ok();
            if let Some((jw, jh)) = dims {
                let area = jw as u64 * jh as u64;
                if jw.max(jh) >= min_side && best.map(|b| area > b.0).unwrap_or(true) {
                    best = Some((area, slice));
                }
            }
        }
        i += 1;
    }
    best.map(|b| b.1)
}

pub fn read_orientation(bytes: &[u8]) -> Option<u16> {
    let exif = exif::Reader::new().read_from_container(&mut Cursor::new(bytes)).ok()?;
    let field = exif.get_field(exif::Tag::Orientation, exif::In::PRIMARY)?;
    field.value.get_uint(0).map(|v| v as u16)
}