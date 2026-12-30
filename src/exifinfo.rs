//! EXIF and basic metadata extraction for the info panel.

use std::io::Cursor;
use std::path::Path;

#[derive(Debug, Clone, Default)]
pub struct ImageInfo {
    pub file_name: String,
    pub path: String,
    /// Absolute path (archive entries as "archive\entry").
    pub full_path: String,
    /// 1-based position in the list and total.
    pub index: Option<(usize, usize)>,
    /// Inner page of a multi-page file, 1-based, and total.
    pub subpage: Option<(usize, usize)>,
    pub width: u32,
    pub height: u32,
    pub file_size: u64,
    pub color_space: String,
    pub bit_depth: String,
    pub compression_ratio: Option<f64>,
    pub camera_make: Option<String>,
    pub camera_model: Option<String>,
    pub aperture: Option<String>,
    pub shutter: Option<String>,
    pub iso: Option<String>,
    pub focal_length: Option<String>,
    pub taken_at: Option<String>,
    pub gps: Option<(f64, f64)>,
    pub orientation_exif: Option<u16>,
}

impl ImageInfo {
    pub fn map_url(&self) -> Option<String> {
        let (lat, lon) = self.gps?;
        Some(format!("https://www.openstreetmap.org/?mlat={lat}&mlon={lon}#map=15/{lat}/{lon}"))
    }
}

fn fmt_rational(r: exif::Rational) -> String {
    if r.denom == 0 {
        return format!("{}", r.num);
    }
    let v = r.num as f64 / r.denom as f64;
    if (v - v.round()).abs() < 1e-6 {
        format!("{}", v.round() as i64)
    } else {
        format!("{v:.1}")
    }
}

fn to_deg(v: &[exif::Rational], _ref_: &str) -> Option<f64> {
    if v.len() < 3 {
        return None;
    }
    let d = v[0].to_f64();
    let m = v[1].to_f64();
    let s = v[2].to_f64();
    Some(d + m / 60.0 + s / 3600.0)
}

pub fn read_info(bytes: &[u8], info: &mut ImageInfo) {
    let Ok(exif) = exif::Reader::new().read_from_container(&mut Cursor::new(bytes)) else { return };
    let get_str = |tag: exif::Tag| -> Option<String> {
        exif.get_field(tag, exif::In::PRIMARY).map(|f| match &f.value {
            exif::Value::Ascii(v) => v
                .iter()
                .flat_map(|s| s.iter().copied())
                .take_while(|&c| c != 0)
                .map(|c| c as char)
                .collect::<String>()
                .trim()
                .to_string(),
            other => format!("{other:?}"),
        })
    };
    info.camera_make = get_str(exif::Tag::Make).filter(|s| !s.is_empty());
    info.camera_model = get_str(exif::Tag::Model).filter(|s| !s.is_empty());
    if let Some(f) = exif.get_field(exif::Tag::FNumber, exif::In::PRIMARY) {
        info.aperture = Some(format!("f/{}", match f.value {
            exif::Value::Rational(ref v) if !v.is_empty() => fmt_rational(v[0]),
            _ => "?".into(),
        }));
    }
    if let Some(f) = exif.get_field(exif::Tag::ExposureTime, exif::In::PRIMARY) {
        info.shutter = Some(match f.value {
            exif::Value::Rational(ref v) if !v.is_empty() => {
                let r = v[0];
                if r.num < r.denom && r.num != 0 {
                    format!("1/{} s", (r.denom as f64 / r.num as f64).round() as i64)
                } else {
                    format!("{} s", fmt_rational(r))
                }
            }
            _ => "?".into(),
        });
    }
    if let Some(f) = exif.get_field(exif::Tag::PhotographicSensitivity, exif::In::PRIMARY) {
        info.iso = Some(format!("{}", f.display_value()));
    }
    if let Some(f) = exif.get_field(exif::Tag::FocalLength, exif::In::PRIMARY) {
        if let exif::Value::Rational(ref v) = f.value {
            if !v.is_empty() {
                info.focal_length = Some(format!("{} mm", fmt_rational(v[0])));
            }
        }
    }
    if let Some(f) = exif.get_field(exif::Tag::DateTimeOriginal, exif::In::PRIMARY) {
        info.taken_at = Some(f.display_value().to_string().trim_matches('"').to_string());
    }
    if let Some(f) = exif.get_field(exif::Tag::Orientation, exif::In::PRIMARY) {
        info.orientation_exif = f.value.get_uint(0).map(|v| v as u16);
    }
    // GPS
    let (lat_f, lon_f) = (
        exif.get_field(exif::Tag::GPSLatitude, exif::In::PRIMARY),
        exif.get_field(exif::Tag::GPSLongitude, exif::In::PRIMARY),
    );
    if let (Some(lat), Some(lon)) = (lat_f, lon_f) {
        let lat_ref = exif
            .get_field(exif::Tag::GPSLatitudeRef, exif::In::PRIMARY)
            .map(|f| f.display_value().to_string())
            .unwrap_or_default();
        let lon_ref = exif
            .get_field(exif::Tag::GPSLongitudeRef, exif::In::PRIMARY)
            .map(|f| f.display_value().to_string())
            .unwrap_or_default();
        let parse = |f: &exif::Field| -> Option<f64> {
            if let exif::Value::Rational(ref v) = f.value {
                to_deg(v, "")
            } else {
                None
            }
        };
        if let (Some(mut la), Some(mut lo)) = (parse(lat), parse(lon)) {
            if lat_ref.to_ascii_uppercase().contains('S') {
                la = -la;
            }
            if lon_ref.to_ascii_uppercase().contains('W') {
                lo = -lo;
            }
            info.gps = Some((la, lo));
        }
    }
    if let Some(f) = exif.get_field(exif::Tag::ColorSpace, exif::In::PRIMARY) {
        info.color_space = match f.value.get_uint(0) {
            Some(1) => "sRGB".into(),
            Some(2) => "Adobe RGB".into(),
            Some(65535) => "Uncalibrated".into(),
            _ => info.color_space.clone(),
        };
    }
}

/// Open a URL in the default browser. macOS and Windows use their built-in system
/// launchers; Linux asks the desktop portal over D-Bus and only then tries the
/// optional xdg-open / gio helpers.
pub fn open_url(url: &str) {
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(url).spawn();
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("rundll32.exe").args(["url.dll,FileProtocolHandler", url]).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if linux::portal_open_uri(url) {
            return;
        }
        linux::spawn_first(&[("xdg-open", &[url]), ("gio", &["open", url])]);
    }
}

/// Show the file selected in the system file manager.
pub fn reveal_in_file_manager(path: &Path) {
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").args(["-R"]).arg(path).spawn();
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("explorer.exe").raw_arg(format!("/select,\"{}\"", path.display())).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        // org.freedesktop.FileManager1 (Nautilus, Dolphin, Nemo, Thunar, Caja, ...) selects
        // the file; without it, open the folder through the portal or a helper.
        if linux::file_manager_show_item(path) {
            return;
        }
        let dir = path.parent().unwrap_or(path);
        if linux::portal_open_uri(&linux::file_uri(dir)) {
            return;
        }
        let d = dir.to_string_lossy().to_string();
        linux::spawn_first(&[("xdg-open", &[d.as_str()]), ("gio", &["open", d.as_str()])]);
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod linux {
    use std::collections::HashMap;
    use std::path::Path;

    pub fn file_uri(path: &Path) -> String {
        use std::os::unix::ffi::OsStrExt;
        let mut out = String::from("file://");
        for &b in path.as_os_str().as_bytes() {
            if b.is_ascii_alphanumeric() || b"/-_.~".contains(&b) {
                out.push(b as char);
            } else {
                out.push_str(&format!("%{b:02X}"));
            }
        }
        out
    }

    pub fn file_manager_show_item(path: &Path) -> bool {
        let Ok(conn) = zbus::blocking::Connection::session() else { return false };
        let uri = file_uri(path);
        conn.call_method(
            Some("org.freedesktop.FileManager1"),
            "/org/freedesktop/FileManager1",
            Some("org.freedesktop.FileManager1"),
            "ShowItems",
            &(vec![uri.as_str()], ""),
        )
        .is_ok()
    }

    pub fn portal_open_uri(uri: &str) -> bool {
        let Ok(conn) = zbus::blocking::Connection::session() else { return false };
        let options: HashMap<&str, zbus::zvariant::Value> = HashMap::new();
        conn.call_method(
            Some("org.freedesktop.portal.Desktop"),
            "/org/freedesktop/portal/desktop",
            Some("org.freedesktop.portal.OpenURI"),
            "OpenURI",
            &("", uri, options),
        )
        .is_ok()
    }

    pub fn spawn_first(cands: &[(&str, &[&str])]) {
        for (cmd, args) in cands {
            if std::process::Command::new(cmd).args(*args).spawn().is_ok() {
                return;
            }
        }
    }
}
