#[macro_use]
mod log;
mod app;
mod discord;
mod diskcache;
mod resolver;
mod icons;
mod login;
mod artcolor;
mod lyric_sources;
mod lyrics;
mod mpris;
mod segments;
mod session;
mod settings;
mod spotify;
mod ui_kit;
mod config;
mod innertube;
mod model;
mod notify;
mod oauth;
mod parse;
mod player;

fn probe(rt: &tokio::runtime::Runtime) {
    use app::Source;
    let client = match app::make_client() {
        Ok(c) => c,
        Err(e) => return eprintln!("auth: {e:#}"),
    };
    let pages: Vec<(&str, Source)> = vec![
        ("home", Source::Browse("FEmusic_home".into())),
        ("explore", Source::Browse("FEmusic_explore".into())),
        ("lib playlists", Source::Browse("FEmusic_liked_playlists".into())),
        ("lib songs", Source::Browse("FEmusic_liked_videos".into())),
        ("lib albums", Source::Browse("FEmusic_liked_albums".into())),
        ("lib artists", Source::Browse("FEmusic_library_corpus_track_artists".into())),
        ("lib subs", Source::Browse("FEmusic_library_corpus_artists".into())),
        ("liked music", Source::Browse("VLLM".into())),
        ("search", Source::Search("daft punk".into(), None)),
    ];
    for (name, src) in pages {
        match rt.block_on(app::load_page(&client, &src)) {
            Ok(p) => {
                let total: usize = p.shelves.iter().map(|s| s.items.len()).sum();
                println!("{name}: title={:?} shelves={} items={total}", p.title, p.shelves.len());
                for s in p.shelves.iter().take(4) {
                    println!("    {:?} ({} items, list={}) first={:?}", s.title, s.items.len(), s.list, s.items.first().map(|i| (&i.title, i.kind)));
                }
            }
            Err(e) => println!("{name}: ERROR {e:#}"),
        }
    }
}

fn main() -> eframe::Result {
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("ytm-gui {}{}", env!("CARGO_PKG_VERSION"), option_env!("YTM_GUI_BUILD").map(|b| format!(" ({b})")).unwrap_or_default());
        return Ok(());
    }
    if let Some(i) = args.iter().position(|a| a == "--write-icon") {
        let ic = icons::window_icon();
        if let (Some(path), Some(img)) = (args.get(i + 1), image::RgbaImage::from_raw(ic.width, ic.height, ic.rgba)) {
            let _ = img.save(path);
        }
        return Ok(());
    }
    if std::env::args().any(|a| a == "--probe") {
        probe(&rt);
        return Ok(());
    }
    logf!("ytm-gui starting (log: ~/.cache/ytm-gui/ytm-gui.log)");
    let _guard = rt.enter();
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([800.0, 500.0])
            .with_title("YouTube Music")
            .with_app_id("ytm-gui")
            .with_icon(std::sync::Arc::new(icons::window_icon())),
        ..Default::default()
    };
    eframe::run_native(
        "YouTube Music",
        opts,
        Box::new(|cc| {
            egui_extras::install_image_loaders(&cc.egui_ctx);
            Ok(Box::new(app::App::new(cc, rt.handle().clone())))
        }),
    )
}
