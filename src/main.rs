mod app;
mod archive;
mod bookmarks;
mod cache;
mod cli;
mod config;
mod decode;
mod exifinfo;
mod icons;
mod instance;
mod library;

use std::path::PathBuf;

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cli = cli::parse(&args);
    let cfg = config::Config::load();
    // "Disallow multiple instances": hand the paths to the running instance and quit.
    let inbox = if cfg.single_instance {
        if instance::forward(&cli.paths) {
            return Ok(());
        }
        instance::listen()
    } else {
        None
    };

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Peekly")
        .with_app_id("peekly")
        .with_inner_size([1280.0, 800.0])
        .with_min_inner_size([400.0, 400.0])
        .with_drag_and_drop(true);
    if cli.fullscreen {
        viewport = viewport.with_fullscreen(true);
    }
    if cli.maximize {
        viewport = viewport.with_maximized(true);
    }
    if let Some((x, y, w, h)) = cli.rect {
        viewport = viewport.with_position([x as f32, y as f32]).with_inner_size([w as f32, h as f32]);
    }
    let options = eframe::NativeOptions { viewport, ..Default::default() };

    let paths: Vec<PathBuf> = cli.paths.clone();
    let recursive = cli.recursive;
    let result = eframe::run_native(
        "peekly",
        options,
        Box::new(move |cc| {
            let ctx = &cc.egui_ctx;
            let mut visuals = egui::Visuals::dark();
            visuals.window_fill = egui::Color32::from_rgba_unmultiplied(24, 24, 24, 230);
            visuals.panel_fill = egui::Color32::from_rgb(18, 18, 18);
            ctx.set_visuals(visuals);
            let mut app = app::App::new(cfg.clone(), cli.clone());
            app.inbox = inbox;
            if !paths.is_empty() {
                app.open_paths(&paths, recursive);
            }
            if let Some(mode) = &cli.mode {
                match mode.as_str() {
                    "fit2window" | "fit2w" => app.zoom_mode = app::ZoomMode::FitWindow,
                    "100" | "actual" => app.zoom_mode = app::ZoomMode::Actual,
                    "fit2width" => app.zoom_mode = app::ZoomMode::FitWidth,
                    "fit2height" => app.zoom_mode = app::ZoomMode::FitHeight,
                    "l2r" => app.spread = app::SpreadMode::LeftToRight,
                    "r2l" => app.spread = app::SpreadMode::RightToLeft,
                    _ => {}
                }
            }
            if cli.foreground {
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            }
            Ok(Box::new(app))
        }),
    );
    archive::cleanup();
    result
}
