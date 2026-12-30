//! Command line parsing for peekly.

#[derive(Debug, Clone, Default)]
pub struct Cli {
    pub recursive: bool,
    pub page: Option<usize>,
    pub select: Option<String>,
    pub mode: Option<String>,
    pub slideshow: bool,
    pub slideshow_interval: Option<f32>,
    pub fullscreen: bool,
    pub maximize: bool,
    pub foreground: bool,
    pub rect: Option<(i32, i32, i32, i32)>,
    pub password: Option<String>,
    pub paths: Vec<std::path::PathBuf>,
}

pub fn parse(args: &[String]) -> Cli {
    let mut c = Cli::default();
    let mut ended = false;
    for a in args {
        if ended {
            c.paths.push(a.into());
            continue;
        }
        if a == "-" {
            ended = true;
            continue;
        }
        if a.starts_with('-') {
            if a == "-r" {
                c.recursive = true;
            } else if let Some(v) = a.strip_prefix("-page:") {
                c.page = v.parse().ok();
            } else if let Some(v) = a.strip_prefix("-select:") {
                c.select = Some(v.to_string());
            } else if let Some(v) = a.strip_prefix("-mode:") {
                c.mode = Some(v.to_string());
            } else if a == "-ss" {
                c.slideshow = true;
            } else if let Some(v) = a.strip_prefix("-ss:") {
                c.slideshow = true;
                c.slideshow_interval = v.parse().ok();
            } else if a == "-fullscreen" {
                c.fullscreen = true;
            } else if a == "-maximize" {
                c.maximize = true;
            } else if a == "-fg" {
                c.foreground = true;
            } else if let Some(v) = a.strip_prefix("-rect:") {
                let p: Vec<i32> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                if p.len() == 4 {
                    c.rect = Some((p[0], p[1], p[2], p[3]));
                }
            } else if let Some(v) = a.strip_prefix("-p:") {
                c.password = Some(v.to_string());
            } else {
                // Unknown switch: treat as path
                c.paths.push(a.into());
            }
        } else {
            c.paths.push(a.into());
        }
    }
    c
}
