//! Sixth Star launcher: a window that starts the runtime.
//!
//! Choose the title's executable (and its package folder, where its DLLs and
//! data are, if that is elsewhere), the console the title sees, the picture
//! (frame rate cap, DLSS upscaling, frame generation) and the runtime's
//! settings, suggested from what this PC has. "Prepare" builds shaders and
//! pipelines ahead (once per translator and driver); "Play" starts the title.
//! The settings are kept in `%LOCALAPPDATA%\sixth-star\launcher.json`.

#![cfg_attr(not(test), windows_subsystem = "windows")]

mod hardware;
mod sdk;
mod theme;

use std::collections::VecDeque;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

use eframe::egui::{self, RichText};
use sdk::Sdk;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
enum FrameGen {
    #[default]
    Off,
    Dlss,
    Fsr,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    title_exe: String,
    /// Empty: the executable's folder.
    package: String,
    /// Empty: `sixth-star.exe` beside the launcher.
    runtime_exe: String,
    cache_dir: String,
    data_dir: String,
    series_s: bool,
    /// 0: no cap.
    fps_cap: u32,
    dlss: bool,
    dlss_mode: String,
    streamline_dir: String,
    framegen: FrameGen,
    framegen_x: u32,
    fidelityfx_dir: String,
    thin: bool,
    copy_runs: bool,
    bury_thread: bool,
    pipeline_workers: u32,
    card_buffers_min_kb: u32,
    upload_pool_mb: u32,
    ask_gap_mb: u32,
    log_all: bool,
    /// Whether new buffers are waited for until they are resident, as new
    /// textures are (off: `VICTORY_WAIT_RESIDENT=textures`).
    wait_buffers: bool,
    /// `KEY=VALUE` or `set "KEY=VALUE"` lines: settings of your own, a title's
    /// shader lists among them; read last.
    extra_settings: String,
    suggested_once: bool,
}

impl Default for Settings {
    fn default() -> Self {
        let home = home();
        Settings {
            title_exe: String::new(),
            package: String::new(),
            runtime_exe: String::new(),
            cache_dir: home.join("cache").display().to_string(),
            data_dir: home.join("data").display().to_string(),
            series_s: true,
            fps_cap: 0,
            dlss: false,
            dlss_mode: "quality".into(),
            streamline_dir: String::new(),
            framegen: FrameGen::Off,
            framegen_x: 2,
            fidelityfx_dir: String::new(),
            thin: true,
            copy_runs: true,
            bury_thread: true,
            pipeline_workers: 6,
            card_buffers_min_kb: 64,
            upload_pool_mb: 1024,
            ask_gap_mb: 128,
            log_all: false,
            wait_buffers: false,
            extra_settings: String::new(),
            suggested_once: false,
        }
    }
}

/// `%LOCALAPPDATA%\sixth-star`.
fn home() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map_or_else(|| PathBuf::from("."), PathBuf::from).join("sixth-star")
}

/// `launcher.json` beside the launcher when there is one (a portable setup,
/// and the same file whichever program started the launcher: a packaged app
/// sees `%LOCALAPPDATA%` redirected to a folder of its own), else in
/// `%LOCALAPPDATA%\sixth-star`.
fn settings_file() -> PathBuf {
    let beside = std::env::current_exe().ok().map(|exe| exe.with_file_name("launcher.json"));
    beside.filter(|p| p.is_file()).unwrap_or_else(|| home().join("launcher.json"))
}

/// The runtime's settings that were measured best on an 8 GB card (the same
/// as the repository's `ab.bat -Configs victorynv`), before the ones the
/// window sets.
const BASE: &[(&str, &str)] = &[
    ("VICTORY_RELAY", "2"),
    ("VICTORY_RELAY_COPY", "1"),
    ("VICTORY_WIDE_BACK", "1"),
    ("VICTORY_CARD_REHASH_RUNS", "1"),
    ("VICTORY_JOIN_PARTS", "8"),
    ("VICTORY_JOIN_COPIES", "1"),
    ("VICTORY_CARD_STEPS", "2"),
    ("VICTORY_CARD_AWAKE", "1"),
    ("VICTORY_INDIRECT_WINDOW", "1"),
    ("VICTORY_INDIRECT_BATCH", "2"),
    ("VICTORY_UPLOAD_AHEAD", "1"),
    ("VICTORY_SHOW_AFTER", "1"),
    ("VICTORY_MAP_THREADS", "1"),
    ("VICTORY_WC_NO_BACK", "1"),
    ("VICTORY_WC_NO_BACK_MIN_KB", "1024"),
    ("VICTORY_SOFT_VIEWS", "copies"),
    ("VICTORY_TEXTURE_POOL", "1"),
    ("VICTORY_RIPE_BLOCKS", "0"),
    ("VICTORY_TEXTURE_NO_WAIT", "1"),
    ("VICTORY_TEXTURE_CATCHUP", "1"),
    ("VICTORY_TEXTURE_STAGE_MS", "24"),
    ("VICTORY_LEVELS_ON_DEMAND", "0"),
    ("VICTORY_PRELUDE_UPLOADS", "1"),
    ("VICTORY_SHOW_NEW_LATER", "1"),
    ("VICTORY_POOL_SMALL", "0"),
    ("VICTORY_TABLED_REREAD", "1"),
    ("VICTORY_QUEUE_HOST_TEXTURES", "0"),
    ("VICTORY_HEAP_SYNC_FIRST", "1"),
    ("VICTORY_SYNC_IN_PLACE", "1"),
    ("VICTORY_SPANS_QUICK", "1"),
    ("VICTORY_SYNC_FINE", "1"),
    ("VICTORY_HEAP_SYNC_AT_SUBMIT", "1"),
    ("VICTORY_BVH_MISS", "1"),
    ("VICTORY_NAN_SCRUB", "1"),
    ("VICTORY_EARLY_DEPTH", "1"),
    ("VICTORY_PIPELINE_BOOK", "1"),
    ("VICTORY_PIPELINE_LOWEST", "0"),
    ("VICTORY_PIPELINE_SLOW", "0"),
    ("VICTORY_SLOT_EVICT", "1"),
    ("VICTORY_ALLOCATOR_TRIM", "1"),
    ("VICTORY_BUDGET_PACK", "1"),
    // As run.bat sets it. VICTORY_SHADER_OPT is part of the translator's
    // key: unset is another key than 0, and the shaders prepared ahead
    // (with run.bat or ab.bat) would not be found.
    ("VICTORY_SHADER_OPT", "0"),
];

impl Settings {
    fn load() -> Settings {
        std::fs::read_to_string(settings_file()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    fn save(&self) {
        let _ = std::fs::create_dir_all(home());
        if let Ok(text) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(settings_file(), text);
        }
    }

    /// The runtime chosen, else `sixth-star.exe` beside the launcher, else the
    /// repository's own build (`target\release\sixth-star.exe` in a folder
    /// above the launcher's, as when it is run from `tools\launcher\target`).
    fn runtime(&self) -> PathBuf {
        let chosen = PathBuf::from(self.runtime_exe.trim());
        if !self.runtime_exe.trim().is_empty() && chosen.is_file() {
            return chosen;
        }
        let me = std::env::current_exe().unwrap_or_default();
        let found = me.parent().map(|d| d.join("sixth-star.exe")).filter(|p| p.is_file()).or_else(|| {
            me.ancestors().skip(2).map(|d| d.join("target").join("release").join("sixth-star.exe")).find(|p| p.is_file())
        });
        match found {
            Some(p) => p,
            None if !self.runtime_exe.trim().is_empty() => chosen,
            None => me.with_file_name("sixth-star.exe"),
        }
    }

    fn package_dir(&self) -> PathBuf {
        if !self.package.trim().is_empty() {
            return PathBuf::from(self.package.trim());
        }
        Path::new(self.title_exe.trim()).parent().map(Path::to_path_buf).unwrap_or_default()
    }

    /// Every `VICTORY_*` variable the runtime gets, in order (later wins).
    fn environment(&self) -> Result<Vec<(String, String)>, String> {
        let mut env: Vec<(String, String)> = BASE.iter().map(|&(k, v)| (k.to_owned(), v.to_owned())).collect();
        let mut set = |k: &str, v: String| env.push((k.to_owned(), v));
        set("VICTORY_CACHE_DIR", self.cache_dir.clone());
        set("VICTORY_DATA_DIR", self.data_dir.clone());
        set("VICTORY_GAME_DIR", self.package_dir().display().to_string());
        set("VICTORY_THIN", u8::from(self.thin).to_string());
        set("VICTORY_COPY_RUNS", u8::from(self.copy_runs).to_string());
        set("VICTORY_BURY_THREAD", u8::from(self.bury_thread).to_string());
        set("VICTORY_PIPELINE_WORKERS", self.pipeline_workers.to_string());
        set("VICTORY_CARD_BUFFERS_MIN_KB", self.card_buffers_min_kb.to_string());
        set("VICTORY_UPLOAD_POOL_MB", self.upload_pool_mb.to_string());
        set("VICTORY_AHEAD_GAP_MB", self.ask_gap_mb.to_string());
        // New memory: textures are waited for until they are resident (a list
        // already sent may read them through a slot); buffers not, by
        // default. Waiting for every buffer was most of the waits, and on a
        // card over its budget one could last most of a second (run of
        // 2026-11-29: 41,000 waits, 20.8 s, the longest 730 ms).
        if !self.wait_buffers {
            set("VICTORY_WAIT_RESIDENT", "textures".into());
        }
        if self.log_all {
            set("VICTORY_LOG_ALL", "1".into());
        }
        // Our frame clock in place of the title's: 0 is no wait (unset, the
        // title's own interval holds it at 30).
        let interval = if self.fps_cap == 0 { "0".to_owned() } else { format!("{:.3}", 1000.0 / f64::from(self.fps_cap)) };
        set("VICTORY_FRAME_INTERVAL_MS", interval);

        if self.dlss {
            set("VICTORY_DLSS", "1".into());
            set("VICTORY_DLSS_MODE", self.dlss_mode.clone());
        }
        if (self.dlss || self.framegen == FrameGen::Dlss) && !self.streamline_dir.trim().is_empty() {
            set("VICTORY_STREAMLINE_DIR", self.streamline_dir.trim().to_owned());
        }
        match self.framegen {
            FrameGen::Off => {}
            FrameGen::Dlss => {
                set("VICTORY_FRAMEGEN", "1".into());
                set("VICTORY_FRAMEGEN_X", self.framegen_x.clamp(2, 6).to_string());
            }
            FrameGen::Fsr => {
                set("VICTORY_FSR_FRAMEGEN", "1".into());
                set("VICTORY_FRAMEGEN_X", "2".into());
                if !self.fidelityfx_dir.trim().is_empty() {
                    set("VICTORY_FIDELITYFX_DIR", self.fidelityfx_dir.trim().to_owned());
                }
            }
        }
        let logs = PathBuf::from(&self.cache_dir).join("logs");
        let _ = std::fs::create_dir_all(&logs);
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        set("VICTORY_LOG_FILE", logs.join(format!("launcher-{stamp}.log")).display().to_string());
        if !self.extra_settings.trim().is_empty() {
            let text = std::fs::read_to_string(self.extra_settings.trim()).map_err(|e| format!("extra settings: {e}"))?;
            env.extend(parse_settings(&text));
        }
        Ok(env)
    }
}

/// `KEY=VALUE` and `set "KEY=VALUE"` lines (a batch file of settings works),
/// `rem`, `::`, `#` and `@echo` lines left out.
fn parse_settings(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for line in text.lines() {
        let mut l = line.trim();
        let lower = l.to_ascii_lowercase();
        if l.is_empty() || l.starts_with('#') || l.starts_with("::") || lower.starts_with("rem") || lower.starts_with("@echo") {
            continue;
        }
        if lower.starts_with("set ") {
            l = l[4..].trim();
        }
        let l = l.trim_matches('"');
        if let Some((k, v)) = l.split_once('=') {
            let k = k.trim();
            if !k.is_empty() && !k.contains(' ') {
                out.push((k.to_owned(), v.to_owned()));
            }
        }
    }
    out
}

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Game,
    Graphics,
    Performance,
    Folders,
    Output,
}

/// Where a download's answer comes: the folder, or why not.
type Fetched = Arc<Mutex<Option<Result<PathBuf, String>>>>;

struct App {
    s: Settings,
    /// The settings as last written, to write them again only when they change.
    saved: String,
    hw: hardware::Hardware,
    suggestion: hardware::Suggestion,
    log: Arc<Mutex<VecDeque<String>>>,
    child: Option<Child>,
    status: String,
    problem: bool,
    stopping: bool,
    tab: Tab,
    /// A download of NVIDIA's or AMD's files under way, and where its answer comes.
    download: Option<(Sdk, Fetched)>,
}

impl App {
    fn new() -> App {
        let hw = hardware::probe();
        let suggestion = hardware::suggest(&hw);
        let mut s = Settings::load();
        if !s.suggested_once {
            s.series_s = suggestion.series_s;
            s.pipeline_workers = suggestion.pipeline_workers;
            s.card_buffers_min_kb = suggestion.card_buffers_min_kb;
            s.suggested_once = true;
        }
        let saved = serde_json::to_string(&s).unwrap_or_default();
        App { s, saved, hw, suggestion, log: Arc::default(), child: None, status: "Ready".into(), problem: false, stopping: false, tab: Tab::Game, download: None }
    }

    fn apply_suggestion(&mut self) {
        self.s.series_s = self.suggestion.series_s;
        self.s.pipeline_workers = self.suggestion.pipeline_workers;
        self.s.card_buffers_min_kb = self.suggestion.card_buffers_min_kb;
    }

    fn autosave(&mut self) {
        if let Ok(now) = serde_json::to_string(&self.s)
            && now != self.saved
        {
            self.s.save();
            self.saved = now;
        }
    }

    fn say(&mut self, text: impl Into<String>, problem: bool) {
        self.status = text.into();
        self.problem = problem;
    }

    fn running(&mut self) -> bool {
        let Some(child) = &mut self.child else { return false };
        let Ok(Some(status)) = child.try_wait() else { return true };
        self.child = None;
        if std::mem::take(&mut self.stopping) {
            self.say("Stopped", false);
        } else if status.success() {
            self.say("Finished", false);
        } else {
            self.say(format!("The runtime ended with {status}. Its last lines are under Output."), true);
        }
        false
    }

    fn start(&mut self, args: Vec<String>, what: &str) {
        self.s.save();
        let runtime = self.s.runtime();
        if !runtime.is_file() {
            self.say(format!("No runtime at {}. Choose it under Folders.", runtime.display()), true);
            return;
        }
        let env = match self.s.environment() {
            Ok(env) => env,
            Err(e) => {
                self.say(e, true);
                return;
            }
        };
        let mut command = Command::new(&runtime);
        command.args(&args).stdout(Stdio::piped()).stderr(Stdio::piped());
        // The runtime's settings are only the window's: none inherited.
        for (k, _) in std::env::vars() {
            if k.starts_with("VICTORY_") {
                command.env_remove(k);
            }
        }
        command.envs(env);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        match command.spawn() {
            Ok(mut child) => {
                self.log.lock().unwrap().clear();
                for stream in [child.stdout.take().map(|s| Box::new(s) as Box<dyn std::io::Read + Send>), child.stderr.take().map(|s| Box::new(s) as Box<dyn std::io::Read + Send>)].into_iter().flatten() {
                    let log = self.log.clone();
                    std::thread::spawn(move || {
                        for line in BufReader::new(stream).lines().map_while(Result::ok) {
                            let mut log = log.lock().unwrap();
                            if log.len() >= 400 {
                                log.pop_front();
                            }
                            log.push_back(line);
                        }
                    });
                }
                self.child = Some(child);
                self.say(what, false);
            }
            Err(e) => self.say(format!("Could not start {}: {e}", runtime.display()), true),
        }
    }

    fn play(&mut self) {
        let exe = self.s.title_exe.trim().to_owned();
        if !Path::new(&exe).is_file() {
            self.say("Choose the game file first.", true);
            return;
        }
        let console = if self.s.series_s { "series-s" } else { "series-x" };
        let args = vec!["run".into(), "--package".into(), self.s.package_dir().display().to_string(), "--console".into(), console.into(), "--execute".into(), exe];
        self.start(args, "Playing");
    }

    fn prepare(&mut self) {
        let package = self.s.package_dir();
        if !package.is_dir() {
            self.say("Choose the game file first.", true);
            return;
        }
        self.start(vec!["preload".into(), package.display().to_string()], "Preparing shaders");
    }

    fn stop(&mut self) {
        if let Some(child) = &mut self.child {
            let _ = child.kill();
            self.stopping = true;
            self.say("Stopping", false);
        }
    }

    fn pick_game(&mut self) {
        if let Some(p) = rfd::FileDialog::new().add_filter("Game", &["exe"]).pick_file() {
            self.s.title_exe = p.display().to_string();
            self.say("Ready", false);
        }
    }

    /// The game's name as its folder has it.
    fn game_name(&self) -> Option<String> {
        let exe = Path::new(self.s.title_exe.trim());
        if self.s.title_exe.trim().is_empty() {
            return None;
        }
        let folder = self.s.package_dir();
        folder.file_name().or_else(|| exe.file_stem()).map(|n| n.to_string_lossy().into_owned())
    }

    fn start_download(&mut self, sdk: Sdk) {
        let answer = Arc::new(Mutex::new(None));
        let to = home().join("sdk");
        let slot = answer.clone();
        std::thread::spawn(move || {
            let got = sdk::fetch(sdk, &to);
            *slot.lock().unwrap() = Some(got);
        });
        self.say(format!("Downloading {}", sdk.name()), false);
        self.download = Some((sdk, answer));
    }

    /// A finished download sets its folder.
    fn poll_download(&mut self) {
        let Some((sdk, answer)) = &self.download else { return };
        let Some(got) = answer.lock().unwrap().take() else { return };
        let sdk = *sdk;
        self.download = None;
        match got {
            Ok(dir) => {
                let dir = dir.display().to_string();
                match sdk {
                    Sdk::Streamline => self.s.streamline_dir = dir,
                    Sdk::FidelityFx => self.s.fidelityfx_dir = dir,
                }
                self.say(format!("{} downloaded and checked", sdk.name()), false);
            }
            Err(e) => self.say(format!("{} not downloaded: {e}", sdk.name()), true),
        }
    }

    fn hero(&mut self, ui: &mut egui::Ui, running: bool) {
        let rect = theme::hero(ui, 250.0);
        let inner = rect.shrink2(egui::vec2(28.0, 20.0));
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::top_down(egui::Align::Min)));
        ui.label(RichText::new("Sixth Star").font(theme::display(44.0)).color(theme::INK));
        let game = self.game_name().unwrap_or_else(|| "No game chosen yet".into());
        ui.label(RichText::new(game).size(17.0).color(theme::INK.gamma_multiply(0.9)));
        let console = if self.s.series_s { "Runs as an Xbox Series S" } else { "Runs as an Xbox Series X" };
        ui.label(RichText::new(console).color(theme::INK.gamma_multiply(0.7)));
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            ui.horizontal(|ui| {
                if running {
                    ui.spinner();
                }
                let colour = if self.problem {
                    theme::CORAL
                } else if running {
                    theme::GOLD
                } else {
                    theme::INK.gamma_multiply(0.7)
                };
                ui.label(RichText::new(&self.status).color(colour));
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if running {
                    if theme::primary(ui, "Stop", true).clicked() {
                        self.stop();
                    }
                } else if self.s.title_exe.trim().is_empty() {
                    if theme::primary(ui, "Choose game", true).clicked() {
                        self.pick_game();
                    }
                } else if theme::primary(ui, "Play", true).clicked() {
                    self.play();
                }
                ui.add_space(4.0);
                if theme::secondary(ui, "Prepare shaders", !running)
                    .on_hover_text("Builds the game's shaders and pipelines ahead, so play does not stutter on them. Once per driver update; it resumes where it stopped.")
                    .clicked()
                {
                    self.prepare();
                }
            });
        });
    }

    fn game_tab(&mut self, ui: &mut egui::Ui) {
        theme::row(ui, "Game file", "The game's executable.", |ui| {
            path_control(ui, &mut self.s.title_exe, Pick::File("Game", &["exe"]), "Not chosen", false);
        });
        theme::row(ui, "Game data folder", "Where the game's DLLs and data are, if not beside the game file.", |ui| {
            path_control(ui, &mut self.s.package, Pick::Folder, "Same as the game file", true);
        });
        theme::row(ui, "Console", "The console the game sees. Series S asks for less video memory and suits cards with 10 GB or less.", |ui| {
            theme::segmented(ui, &mut self.s.series_s, &[(true, "Series S", true), (false, "Series X", true)]);
        });
    }

    fn graphics_tab(&mut self, ui: &mut egui::Ui) {
        theme::row(ui, "Frame rate cap", "Limits how often a frame is shown. None lets the game run as fast as it can.", |ui| {
            theme::segmented(ui, &mut self.s.fps_cap, &[(0, "None", true), (30, "30", true), (40, "40", true), (60, "60", true)]);
        });
        let rtx = self.hw.rtx;
        let dlss_text = if rtx {
            "Renders fewer pixels and has the card fill in the rest. Helps when the graphics card is the limit."
        } else {
            "Needs an NVIDIA RTX graphics card."
        };
        theme::row(ui, "DLSS upscaling", dlss_text, |ui| {
            ui.add_enabled_ui(rtx, |ui| theme::toggle(ui, &mut self.s.dlss));
            if self.s.dlss {
                egui::ComboBox::from_id_salt("dlss_mode").selected_text(&self.s.dlss_mode).show_ui(ui, |ui| {
                    for mode in ["dlaa", "quality", "balanced", "performance", "ultraperformance"] {
                        ui.selectable_value(&mut self.s.dlss_mode, mode.to_owned(), mode);
                    }
                });
            }
        });
        let rtx40 = self.hw.rtx40_or_later;
        theme::row(
            ui,
            "Frame generation",
            "Shows a generated frame between rendered ones: 20 rendered can show as 40, while the game still reacts at 20. Not yet tested with this runtime.",
            |ui| {
                theme::segmented(ui, &mut self.s.framegen, &[(FrameGen::Off, "Off", true), (FrameGen::Dlss, "DLSS", rtx40), (FrameGen::Fsr, "FSR 3", true)]);
                if self.s.framegen == FrameGen::Dlss {
                    ui.add(egui::DragValue::new(&mut self.s.framegen_x).range(2..=6).suffix("×"));
                }
            },
        );
        if self.s.framegen == FrameGen::Fsr && self.s.series_s && !self.s.dlss {
            ui.add_space(6.0);
            theme::note(ui, "On Series S, FSR 3 frame generation runs only with DLSS upscaling on as well: the game's own upscaling is made for Series S sizes only.");
        }
        let busy = self.download.is_some();
        if self.s.dlss || self.s.framegen == FrameGen::Dlss {
            theme::row(ui, "Streamline folder", "NVIDIA's Streamline files (sl.interposer.dll and the rest). Download fetches NVIDIA's release from its GitHub page and checks NVIDIA's signature.", |ui| {
                if theme::small(ui, if busy { "Downloading…" } else { "Download" }).clicked() && !busy {
                    self.start_download(Sdk::Streamline);
                }
                path_control(ui, &mut self.s.streamline_dir, Pick::Folder, "Not chosen", true);
            });
        }
        if self.s.framegen == FrameGen::Fsr {
            theme::row(ui, "FidelityFX folder", "AMD's FidelityFX DLLs. Download fetches AMD's signed files from its FidelityFX SDK on GitHub and checks AMD's signature.", |ui| {
                if theme::small(ui, if busy { "Downloading…" } else { "Download" }).clicked() && !busy {
                    self.start_download(Sdk::FidelityFx);
                }
                path_control(ui, &mut self.s.fidelityfx_dir, Pick::Folder, "Not chosen", true);
            });
        }
    }

    fn performance_tab(&mut self, ui: &mut egui::Ui) {
        ui.add_space(16.0);
        let mut recommend = false;
        egui::Frame::new().fill(theme::WELL).corner_radius(egui::CornerRadius::same(8)).inner_margin(egui::Margin::same(16)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let gpu = if self.hw.gpu.is_empty() { "No graphics card found" } else { &self.hw.gpu };
            ui.label(RichText::new(gpu).font(theme::display(20.0)).color(theme::INK));
            ui.label(
                RichText::new(format!(
                    "{:.0} GB video memory, {} GB memory, {} threads",
                    self.hw.vram_mb as f64 / 1024.0,
                    self.hw.ram_mb.div_ceil(1024),
                    self.hw.threads
                ))
                .color(theme::MUTED),
            );
            ui.add_space(6.0);
            for n in &self.suggestion.notes {
                theme::note(ui, n.as_str());
            }
            ui.add_space(6.0);
            recommend = theme::small(ui, "Use recommended settings").clicked();
        });
        if recommend {
            self.apply_suggestion();
        }
        theme::heading(ui, "Processor");
        theme::row(ui, "Translate on several threads", "Splits the game's command lists across processor cores.", |ui| {
            theme::toggle(ui, &mut self.s.thin);
        });
        theme::row(ui, "Parallel memory copies", "Copies large blocks of game memory on several cores.", |ui| {
            theme::toggle(ui, &mut self.s.copy_runs);
        });
        theme::row(ui, "Release graphics objects in the background", "Frees finished resources on a thread of its own.", |ui| {
            theme::toggle(ui, &mut self.s.bury_thread);
        });
        theme::row(ui, "Pipeline compiles at once", "Fewer with 32 GB of memory or less. Held back on its own when memory runs low.", |ui| {
            ui.add(egui::DragValue::new(&mut self.s.pipeline_workers).range(1..=16));
        });
        theme::heading(ui, "Memory");
        theme::row(ui, "Keep buffers on the graphics card from", "Smaller buffers stay in system memory.", |ui| {
            ui.add(egui::DragValue::new(&mut self.s.card_buffers_min_kb).range(4..=65536).suffix(" KiB"));
        });
        theme::row(ui, "Reusable upload memory", "Upload buffers kept for reuse instead of freed.", |ui| {
            ui.add(egui::DragValue::new(&mut self.s.upload_pool_mb).range(0..=4096).suffix(" MiB"));
        });
        theme::row(ui, "Write-tracking window", "Changed-memory checks this close together are made as one.", |ui| {
            ui.add(egui::DragValue::new(&mut self.s.ask_gap_mb).range(1..=1024).suffix(" MiB"));
        });
        theme::row(
            ui,
            "Wait for new buffers to be on the card",
            "Off: only new textures are waited for. On a full card a wait can take most of a second, a drop in frame rate.",
            |ui| {
                theme::toggle(ui, &mut self.s.wait_buffers);
            },
        );
        theme::heading(ui, "Logging");
        theme::row(ui, "Full logging", "Writes every line. Slower; use it for bug reports.", |ui| {
            theme::toggle(ui, &mut self.s.log_all);
        });
    }

    fn folders_tab(&mut self, ui: &mut egui::Ui) {
        theme::row(ui, "Runtime", "The Sixth Star runtime.", |ui| {
            path_control(ui, &mut self.s.runtime_exe, Pick::File("Runtime", &["exe"]), "Found on its own", true);
        });
        theme::row(ui, "Shader cache", "Shaders and pipelines prepared ahead. A fast drive helps.", |ui| {
            path_control(ui, &mut self.s.cache_dir, Pick::Folder, "Not chosen", false);
        });
        theme::row(ui, "Saves and data", "Where the game's saves and data are kept.", |ui| {
            path_control(ui, &mut self.s.data_dir, Pick::Folder, "Not chosen", false);
        });
        theme::row(ui, "Extra settings", "A text file of KEY=VALUE lines, read last: settings of your own, such as a game's shader lists.", |ui| {
            path_control(ui, &mut self.s.extra_settings, Pick::File("Settings", &["txt", "bat", "cmd", "env"]), "None", true);
        });
    }

    fn output_tab(&mut self, ui: &mut egui::Ui) {
        ui.add_space(14.0);
        let log = self.log.lock().unwrap();
        ui.horizontal(|ui| {
            theme::note(ui, "The runtime's last 400 lines. The full log is in the shader cache's logs folder.");
            if theme::small(ui, "Open logs folder").clicked() {
                let logs = PathBuf::from(&self.s.cache_dir).join("logs");
                let _ = std::fs::create_dir_all(&logs);
                let _ = Command::new("explorer").arg(&logs).spawn();
            }
            if !log.is_empty() && theme::small(ui, "Copy").clicked() {
                ui.ctx().copy_text(log.iter().cloned().collect::<Vec<_>>().join("\n"));
            }
        });
        ui.add_space(8.0);
        egui::Frame::new().fill(theme::WELL).corner_radius(egui::CornerRadius::same(8)).inner_margin(egui::Margin::same(12)).show(ui, |ui| {
            egui::ScrollArea::vertical().id_salt("log").max_height(380.0).auto_shrink([false, true]).stick_to_bottom(true).show(ui, |ui| {
                if log.is_empty() {
                    theme::note(ui, "Nothing yet. The runtime's output shows here once you press Play or Prepare shaders.");
                }
                for line in log.iter() {
                    ui.label(RichText::new(line).monospace().color(theme::MUTED));
                }
            });
        });
    }
}

#[derive(Clone, Copy)]
enum Pick<'a> {
    File(&'a str, &'a [&'a str]),
    Folder,
}

/// A file or folder: its path, quietly, a button to choose another, and one
/// to go back to the default where there is one.
fn path_control(ui: &mut egui::Ui, value: &mut String, pick: Pick, empty: &str, clearable: bool) {
    let set = !value.trim().is_empty();
    // Right to left: the buttons at the row's end, the path filling what is left.
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if clearable && set && theme::small(ui, "Reset").clicked() {
            value.clear();
        }
        if theme::small(ui, "Change…").clicked() {
            let picked = match pick {
                Pick::File(name, ext) => rfd::FileDialog::new().add_filter(name, ext).pick_file(),
                Pick::Folder => rfd::FileDialog::new().pick_folder(),
            };
            if let Some(p) = picked {
                *value = p.display().to_string();
            }
        }
        let width = ui.available_width();
        ui.allocate_ui_with_layout(egui::Vec2::new(width, 28.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_min_width(width);
            let set = !value.trim().is_empty();
            let shown = if set { value.as_str() } else { empty };
            let label = ui.add(egui::Label::new(RichText::new(shown).color(if set { theme::INK.gamma_multiply(0.85) } else { theme::MUTED })).truncate());
            if set {
                label.on_hover_text(value.as_str());
            }
        });
    });
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let running = self.running();
        if running {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
        self.autosave();
        self.poll_download();
        if self.download.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
        egui::CentralPanel::default().frame(egui::Frame::new().fill(theme::DUSK)).show(ctx, |ui| {
            self.hero(ui, running);
            egui::Frame::new().inner_margin(egui::Margin::symmetric(28, 0)).show(ui, |ui| {
                ui.add_space(14.0);
                theme::tabs(
                    ui,
                    &mut self.tab,
                    &[(Tab::Game, "Game"), (Tab::Graphics, "Graphics"), (Tab::Performance, "Performance"), (Tab::Folders, "Folders"), (Tab::Output, "Output")],
                );
                egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    match self.tab {
                        Tab::Game => self.game_tab(ui),
                        Tab::Graphics => self.graphics_tab(ui),
                        Tab::Performance => self.performance_tab(ui),
                        Tab::Folders => self.folders_tab(ui),
                        Tab::Output => self.output_tab(ui),
                    }
                    ui.add_space(24.0);
                });
            });
        });
    }
}

fn main() -> eframe::Result {
    // `--play` / `--prepare`: the saved settings, no window; the runtime's
    // output goes to this process's, and its exit code is this one's.
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(what) = args.iter().find(|a| *a == "--play" || *a == "--prepare") {
        let mut app = App::new();
        if what == "--play" { app.play() } else { app.prepare() }
        let Some(mut child) = app.child.take() else {
            eprintln!("{}", app.status);
            std::process::exit(2);
        };
        let code = child.wait().map_or(1, |s| s.code().unwrap_or(1));
        // (The readers end with the pipes.)
        std::thread::sleep(std::time::Duration::from_millis(200));
        for line in app.log.lock().unwrap().iter() {
            println!("{line}");
        }
        std::process::exit(code);
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title("Sixth Star").with_inner_size([960.0, 780.0]).with_min_inner_size([820.0, 640.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Sixth Star",
        options,
        Box::new(|cc| {
            theme::apply(&cc.egui_ctx);
            Ok(Box::new(App::new()))
        }),
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_runtime_gets_what_run_bat_gives_it() {
        let s = super::Settings { cache_dir: std::env::temp_dir().display().to_string(), ..Default::default() };
        let env = s.environment().unwrap();
        let get = |k: &str| env.iter().rev().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
        assert_eq!(get("VICTORY_SHADER_OPT"), Some("0"), "the translator key of shaders prepared with run.bat");
        assert_eq!(get("VICTORY_FRAME_INTERVAL_MS"), Some("0"));
        let capped = super::Settings { fps_cap: 30, series_s: false, ..s };
        let env = capped.environment().unwrap();
        assert!(env.iter().any(|(k, v)| k == "VICTORY_FRAME_INTERVAL_MS" && v == "33.333"));
    }

    #[test]
    fn settings_lines_are_read_from_batch_and_plain_forms() {
        let got = super::parse_settings("@echo off\nrem a note\nset \"VICTORY_A=1,2\"\nVICTORY_B=x\n# c\n:: d\n");
        assert_eq!(got, vec![("VICTORY_A".into(), "1,2".into()), ("VICTORY_B".into(), "x".into())]);
    }
}
