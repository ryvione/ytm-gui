use crate::config::Auth;
use anyhow::Context as _;
use crate::icons::{Icon, icon};
use crate::innertube::Client;
use crate::lyrics::{self, Lyrics};
use crate::model::*;
use crate::mpris::Mpris;
use crate::parse;
use crate::diskcache::DiskCache;
use crate::player::Player;
use crate::resolver::Resolver;
use crate::session;
use egui::{Align, Color32, RichText, Sense, Vec2};
use souvlaki::MediaControlEvent;
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use crate::ui_kit::*;

mod account;
mod frame;
mod library;
mod messages;
mod nav;
mod playback;
mod skips;
mod spotify_mode;
mod views;
mod widgets;
use frame::*;
use skips::*;
use spotify_mode::*;
use widgets::*;

const CARD: Color32 = ELEVATED;
const RED: Color32 = Color32::from_rgb(255, 0, 0);

const SP_LIB: (&str, &str) = ("splib", "sp:library");

const SIDE_LIB: [(&str, &str, &str); 3] = [
    ("Playlists", "lib:playlists", "FEmusic_liked_playlists"),
    ("Albums", "lib:albums", "FEmusic_liked_albums"),
    ("Artists", "lib:artists", "FEmusic_library_corpus_track_artists"),
];

enum Msg {
    Page(String, Result<PageData, String>),
    PageMore(String, String, Result<(Vec<Item>, Option<String>), String>),
    Radio(String, Vec<Item>),
    Lyrics(String, Option<Lyrics>),
    Toast(String),
    LikeResult(String, bool),
    Segments(String, Vec<crate::segments::Seg>),
    Resolved(String, Option<String>),
    Account(Account),
    DeviceCode(String, String),
    SignedIn(Client, Option<String>),
    LoginFailed(String),
    Suggestions(String, Vec<String>),
    ArtColor(String, Option<Color32>),
    LibDone { toast: String, refresh: Vec<String>, open: Option<String>, back: bool },
    SpotifyLogin(Result<std::sync::Arc<crate::spotify::Spotify>, String>),
    Matched(String, Option<String>),
    Audio(String, Option<String>),
    SpSaved(Vec<String>, bool, String),
}

enum Dialog {
    Create { name: String, desc: String, privacy: usize, songs: Vec<String>, focus: bool },
    Rename { pid: String, name: String, focus: bool },
    Delete { pid: String, name: String },
}

const PRIVACY: [(&str, &str); 3] = [("Private", "PRIVATE"), ("Unlisted", "UNLISTED"), ("Public", "PUBLIC")];

#[derive(Clone, PartialEq)]
enum Account {
    Unknown,
    SignedIn(Option<String>),
    SignedOut,
}

#[derive(Default)]
struct LoginForm {
    text: String,
    auth_user: String,
    busy: bool,
    error: Option<String>,
    google: Option<(String, String)>,
    cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    advanced: bool,
}

pub fn make_client() -> anyhow::Result<Client> {
    if let Some(s) = crate::oauth::Session::load() {
        return Client::with_oauth(s, crate::config::brand_account_id());
    }
    Auth::load().and_then(Client::new)
}

#[derive(Clone, PartialEq)]
pub enum Source {
    Browse(String),
    Search(String, Option<&'static str>),
}

#[derive(Default)]
struct Slot {
    data: Option<PageData>,
    error: Option<String>,
    loading: bool,
}

#[derive(Clone)]
enum LState {
    Loading,
    Done(Option<std::sync::Arc<Lyrics>>),
}

#[derive(Clone, Copy, PartialEq)]
enum Right {
    NowPlaying,
    Queue,
    Lyrics,
}

pub struct App {
    rt: tokio::runtime::Handle,
    client: Option<Client>,
    auth_error: Option<String>,
    account: Account,
    login: LoginForm,
    side_lib: usize,
    unmute_to: f64,
    notified_for: Option<String>,
    search_open: bool,
    suggest: Vec<String>,
    suggest_for: String,
    suggest_typed: Instant,
    suggest_sel: Option<usize>,
    colors: HashMap<String, Option<Color32>>,
    dialog: Option<Dialog>,
    drag: Option<(String, usize, usize)>,
    show_help: bool,
    player: Option<Player>,
    player_error: Option<String>,
    mpris: Option<Mpris>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    pages: HashMap<String, Slot>,
    sources: HashMap<String, Source>,
    nav: Vec<String>,
    search_text: String,
    search_filter: usize,
    queue: Vec<Item>,
    qpos: usize,
    started: bool,
    resolver: Resolver,
    cache: std::sync::Arc<DiskCache>,
    waiting_for: Option<String>,
    waiting_start: Option<f64>,
    waiting_since: Instant,
    fallback_for: Option<String>,
    counted: Option<String>,
    resume_pos: Option<f64>,
    shuffle: bool,
    repeat: u8,
    right: Option<Right>,
    lyrics: HashMap<String, LState>,
    last_lyric_line: Option<usize>,
    add_menu: bool,
    add_target: Option<Item>,
    ctx_menu: Option<CtxMenu>,
    toast: Option<(String, Instant)>,
    last_save: Instant,
    last_evict: Instant,
    dirty: bool,
    rng: u64,
    settings: crate::settings::Settings,
    applied_scale: f32,
    discord: crate::discord::Discord,
    rpc_sent: Option<(Option<String>, bool, i64)>,
    lyric_off: f32,
    lyric_manual: Option<Instant>,
    xfade_done_for: Option<String>,
    shuffle_next: Option<(usize, String)>,
    segs: HashMap<String, Option<Vec<crate::segments::Seg>>>,
    stitched: Option<String>,
    held: Option<(String, String, Option<f64>, Instant)>,
    ctx: egui::Context,
    spotify: Option<std::sync::Arc<crate::spotify::Spotify>>,
    spotify_busy: bool,
    matches: crate::spotify::Matches,
    matching: std::collections::HashSet<String>,
    matching_for: Option<String>,
    audio: HashMap<String, Option<String>>,
    audio_checking: std::collections::HashSet<String>,
    audio_for: Option<(String, Option<f64>)>,
    sp_filter: Option<Kind>,
    sp_find: String,
}

const FILTERS: [(&str, Option<&str>); 5] = [
    ("All", None),
    ("Songs", Some("EgWKAQIIAWoMEA4QChADEAQQCRAF")),
    ("Videos", Some("EgWKAQIQAWoMEA4QChADEAQQCRAF")),
    ("Albums", Some("EgWKAQIYAWoMEA4QChADEAQQCRAF")),
    ("Artists", Some("EgWKAQIgAWoMEA4QChADEAQQCRAF")),
];

const LIB_TABS: [(&str, &str, &str); 5] = [
    ("Playlists", "lib:playlists", "FEmusic_liked_playlists"),
    ("Songs", "lib:songs", "FEmusic_liked_videos"),
    ("Albums", "lib:albums", "FEmusic_liked_albums"),
    ("Artists", "lib:artists", "FEmusic_library_corpus_track_artists"),
    ("Subscriptions", "lib:subs", "FEmusic_library_corpus_artists"),
];

pub async fn load_page(client: &Client, src: &Source) -> anyhow::Result<PageData> {
    let first = match src {
        Source::Browse(id) => client.browse(id).await?,
        Source::Search(q, p) => client.search(q, *p).await?,
    };
    let personal = matches!(src, Source::Browse(id) if id.starts_with("FEmusic_liked") || id.starts_with("FEmusic_library") || id == "VLLM");
    if personal && parse::logged_in(&first) == Some(false) {
        anyhow::bail!(
            "YouTube Music says you are signed out: the saved login has expired or was revoked. \
             Sign in again to see your library."
        );
    }
    let mut page = parse::page(&first);
    let is_home = matches!(src, Source::Browse(id) if id == "FEmusic_home");
    if !is_home {
        if matches!(src, Source::Search(..)) {
            page.continuation = None;
        }
        return Ok(page);
    }
    for _ in 0..3 {
        let Some(tok) = page.continuation.take() else { break };
        let Ok(v) = client.browse_continuation(&tok).await else { break };
        if is_home {
            let more = parse::page(&v);
            page.shelves.extend(more.shelves);
            page.continuation = more.continuation;
        } else {
            let (items, next) = parse::continuation_items(&v);
            if items.is_empty() {
                break;
            }
            if let Some(last) = page.shelves.last_mut() {
                last.items.extend(items);
            }
            page.continuation = next;
        }
    }
    page.continuation = None;
    Ok(page)
}

pub async fn load_more(client: &Client, token: &str) -> anyhow::Result<(Vec<Item>, Option<String>)> {
    let v = client.browse_continuation(token).await?;
    Ok(parse::continuation_items(&v))
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, rt: tokio::runtime::Handle) -> Self {
        let mut v = egui::Visuals::dark();
        v.panel_fill = BG;
        v.window_fill = Color32::from_rgb(40, 40, 40);
        v.window_stroke = egui::Stroke::new(1.0, Color32::from_gray(55));
        v.window_corner_radius = egui::CornerRadius::same(8);
        v.menu_corner_radius = egui::CornerRadius::same(6);
        v.extreme_bg_color = ELEVATED;
        v.faint_bg_color = SURFACE;
        v.hyperlink_color = Color32::WHITE;
        v.widgets.noninteractive.bg_fill = SURFACE;
        v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, Color32::from_gray(45));
        for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
            w.corner_radius = egui::CornerRadius::same(6);
        }
        v.widgets.inactive.weak_bg_fill = ELEVATED;
        v.widgets.inactive.bg_fill = ELEVATED;
        v.widgets.hovered.weak_bg_fill = HOVER;
        v.widgets.hovered.bg_fill = HOVER;
        v.selection.bg_fill = RED;
        cc.egui_ctx.set_visuals(v);
        cc.egui_ctx.all_styles_mut(|st| {
            st.spacing.scroll = egui::style::ScrollStyle::floating();
            st.spacing.button_padding = Vec2::new(12.0, 6.0);
            st.spacing.item_spacing = Vec2::new(8.0, 6.0);
        });

        let settings = crate::settings::Settings::load();
        let a = settings.accent_rgb();
        cc.egui_ctx.all_styles_mut(|st| st.visuals.selection.bg_fill = Color32::from_rgb(a[0], a[1], a[2]));
        cc.egui_ctx.set_zoom_factor(settings.ui_scale);
        let (tx, rx) = channel();
        let (client, auth_error) = match make_client() {
            Ok(c) => (Some(c), None),
            Err(e) => (None, Some(format!("{e:#}"))),
        };
        let sess = session::load();
        let (player, player_error) =
            match Player::start(sess.volume.unwrap_or(80.0), Some(Auth::cookies_path()), cc.egui_ctx.clone()) {
                Ok(p) => (Some(p), None),
                Err(e) => (None, Some(format!("Could not start mpv: {e}"))),
            };
        let qpos = sess.index.min(sess.queue.len().saturating_sub(1));
        let resume_pos = sess
            .resume
            .filter(|(id, _)| sess.queue.get(qpos).and_then(|i| i.video_id.as_deref()) == Some(id.as_str()))
            .map(|(_, p)| p);
        let cookies = Some(Auth::cookies_path());
        let resolver = {
            let (tx2, ctx2) = (tx.clone(), cc.egui_ctx.clone());
            Resolver::new(
                rt.clone(),
                cookies.clone(),
                std::sync::Arc::new(move |id, url| {
                    let _ = tx2.send(Msg::Resolved(id, url));
                    ctx2.request_repaint();
                }),
            )
        };
        let cache = std::sync::Arc::new(DiskCache::new(rt.clone(), cookies));
        cache.configure(settings.cache_mb, settings.cache_plays);
        if let Some(id) = sess.queue.get(qpos).and_then(|i| i.video_id.clone()) {
            if cache.path(&id).is_none() {
                resolver.resolve(&id, false);
            }
        }
        let mut app = Self {
            resolver,
            cache,
            waiting_for: None,
            waiting_start: None,
            waiting_since: Instant::now(),
            fallback_for: None,
            counted: None,
            rt,
            client,
            auth_error,
            account: Account::Unknown,
            login: LoginForm::default(),
            side_lib: 0,
            unmute_to: 0.0,
            notified_for: None,
            search_open: false,
            suggest: Vec::new(),
            suggest_for: String::new(),
            suggest_typed: Instant::now(),
            suggest_sel: None,
            colors: HashMap::new(),
            dialog: None,
            drag: None,
            show_help: false,
            player,
            player_error,
            mpris: Mpris::new(cc.egui_ctx.clone()),
            tx,
            rx,
            pages: HashMap::new(),
            sources: HashMap::new(),
            nav: vec![],
            search_text: String::new(),
            search_filter: 0,
            queue: sess.queue,
            qpos,
            started: false,
            resume_pos,
            shuffle: sess.shuffle,
            repeat: match sess.repeat.as_str() {
                "all" => 1,
                "one" => 2,
                _ => 0,
            },
            right: Some(Right::NowPlaying),
            lyrics: HashMap::new(),
            applied_scale: settings.ui_scale,
            discord: {
                let d = crate::discord::Discord::start();
                d.send(crate::discord::Cmd::Configure(settings.discord_client_id.clone()));
                d
            },
            rpc_sent: None,
            lyric_off: 0.0,
            lyric_manual: None,
            xfade_done_for: None,
            shuffle_next: None,
            segs: HashMap::new(),
            stitched: None,
            held: None,
            ctx: cc.egui_ctx.clone(),
            spotify: crate::spotify::Spotify::load(),
            spotify_busy: false,
            matches: crate::spotify::Matches::load(),
            matching: Default::default(),
            matching_for: None,
            sp_filter: None,
            audio: HashMap::new(),
            audio_checking: Default::default(),
            audio_for: None,
            sp_find: String::new(),
            settings,
            last_lyric_line: None,
            add_menu: false,
            add_target: None,
            ctx_menu: None,
            toast: None,
            last_save: Instant::now(),
            last_evict: Instant::now(),
            dirty: false,
            rng: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1) | 1,
        };
        app.check_account(&cc.egui_ctx);
        app.go("home", app.home_src(), &cc.egui_ctx);
        if !app.settings.welcomed {
            app.nav.push("welcome".into());
        }
        app
    }

    fn rand(&mut self) -> u64 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        self.rng
    }

    fn accent(&self) -> Color32 {
        let a = self.settings.accent_rgb();
        Color32::from_rgb(a[0], a[1], a[2])
    }

    fn toggle_lyrics_view(&mut self) {
        if self.nav.last().map(String::as_str) == Some("lyrics") {
            self.nav.pop();
        } else {
            self.nav.push("lyrics".into());
            if self.right == Some(Right::Lyrics) {
                self.right = Some(Right::NowPlaying);
            }
            self.last_lyric_line = None;
        }
    }

    fn art_color(&mut self, url: &str, ctx: &egui::Context) -> Option<Color32> {
        if let Some(c) = self.colors.get(url) {
            return *c;
        }
        if self.colors.len() > 400 {
            self.colors.clear();
        }
        self.colors.insert(url.to_string(), None);
        let (tx, ctx, url) = (self.tx.clone(), ctx.clone(), url.to_string());
        self.rt.spawn(async move {
            let c = crate::artcolor::fetch(url.clone()).await;
            let _ = tx.send(Msg::ArtColor(url, c));
            ctx.request_repaint();
        });
        None
    }

    fn share(&mut self, url: Option<String>, ctx: &egui::Context) {
        match url {
            Some(u) => {
                ctx.copy_text(u);
                self.toast("Link copied to clipboard");
            }
            None => self.toast("Nothing to share here"),
        }
    }

    fn toast(&mut self, s: impl Into<String>) {
        self.toast = Some((s.into(), Instant::now()));
    }

}

impl Drop for App {
    fn drop(&mut self) {
        self.save_session();
    }
}

static IMG_USED: std::sync::LazyLock<std::sync::Mutex<HashMap<String, Instant>>> =
    std::sync::LazyLock::new(Default::default);

struct MenuReq {
    item: Item,
    pos: egui::Pos2,
    qidx: Option<usize>,
}

static MENU_REQ: std::sync::Mutex<Option<MenuReq>> = std::sync::Mutex::new(None);

#[derive(Clone)]
struct CtxMenu {
    item: Item,
    pos: egui::Pos2,
    qidx: Option<usize>,
    fresh: bool,
    from_pl: Option<(String, String)>,
}

enum MAct {
    PlayNow,
    PlayNext,
    AddQueue,
    SaveTo,
    Like(bool),
    Open,
    Share,
    RemoveQ(usize),
    RemoveFromPl(String, String),
    SpSave(bool),
}

static HOVER_PF: std::sync::Mutex<Option<(String, Instant, bool)>> = std::sync::Mutex::new(None);
static PREFETCH: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

enum Act {
    Play(Item),
    PlayList(Vec<Item>, usize),
    Shuffle(Vec<Item>),
    Open(Item),
    SpSave(Vec<String>, bool),
}

const HOLD_FOR_SEGS: Duration = Duration::from_millis(1500);
