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
mod theme;

use std::collections::VecDeque;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

use eframe::egui;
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
            extra_settings: String::new(),
            suggested_once: false,
        }
    }
}

/// `%LOCALAPPDATA%\sixth-star`.
fn home() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map_or_else(|| PathBuf::from("."), PathBuf::from).join("sixth-star")
}

fn settings_file() -> PathBuf {
    home().join("launcher.json")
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

    fn runtime(&self) -> PathBuf {
        if !self.runtime_exe.trim().is_empty() {
            return PathBuf::from(self.runtime_exe.trim());
        }
        std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join("sixth-star.exe"))).unwrap_or_else(|| "sixth-star.exe".into())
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
        if self.log_all {
            set("VICTORY_LOG_ALL", "1".into());
        }
        if let Some(us) = 1_000_000u32.checked_div(self.fps_cap) {
            set("VICTORY_FRAME_INTERVAL_US", us.to_string());
        }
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

struct App {
    s: Settings,
    hw: hardware::Hardware,
    suggestion: hardware::Suggestion,
    log: Arc<Mutex<VecDeque<String>>>,
    child: Option<Child>,
    status: String,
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
        App { s, hw, suggestion, log: Arc::default(), child: None, status: "Ready.".into() }
    }

    fn apply_suggestion(&mut self) {
        self.s.series_s = self.suggestion.series_s;
        self.s.pipeline_workers = self.suggestion.pipeline_workers;
        self.s.card_buffers_min_kb = self.suggestion.card_buffers_min_kb;
    }

    fn running(&mut self) -> bool {
        match &mut self.child {
            Some(child) => match child.try_wait() {
                Ok(Some(status)) => {
                    self.status = format!("Ended ({status}).");
                    self.child = None;
                    false
                }
                _ => true,
            },
            None => false,
        }
    }

    fn start(&mut self, args: Vec<String>, what: &str) {
        self.s.save();
        let runtime = self.s.runtime();
        if !runtime.is_file() {
            self.status = format!("No runtime at {}: set it under Runtime.", runtime.display());
            return;
        }
        let env = match self.s.environment() {
            Ok(env) => env,
            Err(e) => {
                self.status = e;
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
                self.status = format!("{what}…");
            }
            Err(e) => self.status = format!("Could not start {}: {e}", runtime.display()),
        }
    }

    fn play(&mut self) {
        let exe = self.s.title_exe.trim().to_owned();
        if !Path::new(&exe).is_file() {
            self.status = "Choose the title's executable first.".into();
            return;
        }
        let console = if self.s.series_s { "series-s" } else { "series-x" };
        let args = vec!["run".into(), "--package".into(), self.s.package_dir().display().to_string(), "--console".into(), console.into(), "--execute".into(), exe];
        self.start(args, "Playing");
    }

    fn prepare(&mut self) {
        let package = self.s.package_dir();
        if !package.is_dir() {
            self.status = "Choose the title's executable (or package folder) first.".into();
            return;
        }
        self.start(vec!["preload".into(), package.display().to_string()], "Preparing shaders and pipelines (once per translator and driver; it goes on where it stopped)");
    }
}

fn path_row(ui: &mut egui::Ui, label: &str, value: &mut String, folder: bool, filter: Option<(&str, &[&str])>) {
    ui.horizontal(|ui| {
        theme::field_label(ui, label);
        ui.add(egui::TextEdit::singleline(value).desired_width(ui.available_width() - 96.0));
        if ui.button("Browse…").clicked() {
            let mut dialog = rfd::FileDialog::new();
            if let Some((name, ext)) = filter {
                dialog = dialog.add_filter(name, ext);
            }
            let picked = if folder { dialog.pick_folder() } else { dialog.pick_file() };
            if let Some(p) = picked {
                *value = p.display().to_string();
            }
        }
    });
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let running = self.running();
        if running {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
        egui::TopBottomPanel::bottom("actions")
            .frame(egui::Frame::new().fill(theme::CARD).inner_margin(egui::Margin::symmetric(18, 12)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if theme::big_button(ui, "▶  PLAY", theme::PINK, !running) {
                        self.play();
                    }
                    if theme::big_button(ui, "Prepare shaders", theme::VIOLET, !running) {
                        self.prepare();
                    }
                    if running && theme::big_button(ui, "■  Stop", egui::Color32::from_rgb(0x55, 0x22, 0x44), true)
                        && let Some(child) = &mut self.child
                    {
                        let _ = child.kill();
                    }
                    if ui.button("Save").clicked() {
                        self.s.save();
                        self.status = format!("Saved to {}.", settings_file().display());
                    }
                    ui.add_space(6.0);
                    let colour = if running { theme::CYAN } else { theme::MUTED };
                    ui.label(egui::RichText::new(&self.status).color(colour));
                });
            });
        egui::CentralPanel::default().frame(egui::Frame::new().fill(theme::NIGHT)).show(ctx, |ui| {
            theme::header(ui, "A compatibility layer for Xbox Series titles · your own dump, no game files included");
            egui::ScrollArea::vertical().show(ui, |ui| {
                egui::Frame::new().inner_margin(egui::Margin::symmetric(16, 12)).show(ui, |ui| {
                    theme::card(ui, "Title", |ui| {
                        path_row(ui, "Executable", &mut self.s.title_exe, false, Some(("Executable", &["exe"])));
                        path_row(ui, "Package folder", &mut self.s.package, true, None);
                        theme::note(ui, "The package folder holds the title's DLLs, manifest and data. Empty: the executable's folder.");
                    });

                    theme::card(ui, "This PC", |ui| {
                        ui.label(
                            egui::RichText::new(format!(
                                "{}   ·   {} MB video memory   ·   {} GB RAM   ·   {} threads",
                                if self.hw.gpu.is_empty() { "no graphics card found" } else { &self.hw.gpu },
                                self.hw.vram_mb,
                                self.hw.ram_mb.div_ceil(1024),
                                self.hw.threads
                            ))
                            .color(theme::CYAN)
                            .strong(),
                        );
                        for n in &self.suggestion.notes {
                            theme::note(ui, format!("•  {n}"));
                        }
                        if ui.button("Use the suggested settings").clicked() {
                            self.apply_suggestion();
                        }
                    });

                    theme::card(ui, "Picture", |ui| {
                        ui.horizontal(|ui| {
                            theme::field_label(ui, "Console");
                            ui.selectable_value(&mut self.s.series_s, true, "Xbox Series S  ·  lighter");
                            ui.selectable_value(&mut self.s.series_s, false, "Xbox Series X");
                        });
                        ui.horizontal(|ui| {
                            theme::field_label(ui, "Frame rate cap");
                            for (cap, name) in [(0, "none"), (30, "30"), (40, "40"), (60, "60")] {
                                ui.selectable_value(&mut self.s.fps_cap, cap, name);
                            }
                        });
                        ui.horizontal(|ui| {
                            theme::field_label(ui, "Upscaling");
                            ui.add_enabled(self.hw.rtx, egui::Checkbox::new(&mut self.s.dlss, "DLSS"));
                            ui.add_enabled_ui(self.s.dlss, |ui| {
                                egui::ComboBox::from_id_salt("dlss_mode").selected_text(&self.s.dlss_mode).show_ui(ui, |ui| {
                                    for mode in ["dlaa", "quality", "balanced", "performance", "ultraperformance"] {
                                        ui.selectable_value(&mut self.s.dlss_mode, mode.to_owned(), mode);
                                    }
                                });
                            });
                        });
                        ui.horizontal(|ui| {
                            theme::field_label(ui, "Frame generation");
                            ui.selectable_value(&mut self.s.framegen, FrameGen::Off, "off");
                            ui.add_enabled_ui(self.hw.rtx40_or_later, |ui| {
                                ui.selectable_value(&mut self.s.framegen, FrameGen::Dlss, "DLSS · RTX 40+");
                            });
                            ui.selectable_value(&mut self.s.framegen, FrameGen::Fsr, "AMD FSR 3 · 2x");
                            if self.s.framegen == FrameGen::Dlss {
                                ui.add(egui::DragValue::new(&mut self.s.framegen_x).range(2..=6).suffix("x"));
                            }
                        });
                        theme::note(
                            ui,
                            "Frame generation shows frames between rendered ones: 20 rendered can show as 40, but the title reacts at 20, \
                             with a little more delay. Not yet tested with this runtime on a title. DLSS and FSR need NVIDIA's Streamline \
                             files and AMD's FidelityFX DLLs, which you get from them; this program downloads nothing.",
                        );
                        if self.s.dlss || self.s.framegen == FrameGen::Dlss {
                            path_row(ui, "Streamline folder", &mut self.s.streamline_dir, true, None);
                        }
                        if self.s.framegen == FrameGen::Fsr {
                            path_row(ui, "FidelityFX folder", &mut self.s.fidelityfx_dir, true, None);
                        }
                    });

                    theme::card(ui, "Performance and memory", |ui| {
                        ui.checkbox(&mut self.s.thin, "Translate the title's command lists on several threads");
                        ui.checkbox(&mut self.s.copy_runs, "Title memory copies on several threads");
                        ui.checkbox(&mut self.s.bury_thread, "Release GPU objects on a thread of their own");
                        ui.horizontal(|ui| {
                            ui.label("Pipeline compiles at once");
                            ui.add(egui::DragValue::new(&mut self.s.pipeline_workers).range(1..=16));
                            theme::note(ui, "fewer with 32 GB of RAM or less; held back anyway when memory runs short");
                        });
                        ui.horizontal(|ui| {
                            ui.label("Buffers kept on the card from");
                            ui.add(egui::DragValue::new(&mut self.s.card_buffers_min_kb).range(4..=65536).suffix(" KiB"));
                            theme::note(ui, "smaller ones stay in the PC's memory");
                        });
                        ui.horizontal(|ui| {
                            ui.label("Upload buffers kept for reuse");
                            ui.add(egui::DragValue::new(&mut self.s.upload_pool_mb).range(0..=4096).suffix(" MiB"));
                        });
                        ui.horizontal(|ui| {
                            ui.label("Write-tracking askings joined across");
                            ui.add(egui::DragValue::new(&mut self.s.ask_gap_mb).range(1..=1024).suffix(" MiB"));
                        });
                        ui.checkbox(&mut self.s.log_all, "Log every line (slower; for reports)");
                    });

                    theme::card(ui, "Runtime and folders", |ui| {
                        path_row(ui, "Runtime", &mut self.s.runtime_exe, false, Some(("Executable", &["exe"])));
                        theme::note(ui, "Empty: sixth-star.exe beside this launcher.");
                        path_row(ui, "Cache", &mut self.s.cache_dir, true, None);
                        path_row(ui, "Saves and data", &mut self.s.data_dir, true, None);
                        path_row(ui, "Extra settings", &mut self.s.extra_settings, false, None);
                        theme::note(ui, "KEY=VALUE lines (or set \"KEY=VALUE\"), read last: settings of your own, a title's shader lists among them.");
                    });

                    theme::card(ui, "Output", |ui| {
                        let log = self.log.lock().unwrap();
                        egui::Frame::new().fill(egui::Color32::from_rgb(0x0b, 0x06, 0x14)).corner_radius(egui::CornerRadius::same(6)).inner_margin(egui::Margin::same(8)).show(ui, |ui| {
                            egui::ScrollArea::vertical().id_salt("log").max_height(200.0).stick_to_bottom(true).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                if log.is_empty() {
                                    theme::note(ui, "The runtime's output shows here.");
                                }
                                for line in log.iter() {
                                    ui.label(egui::RichText::new(line).monospace().color(theme::MUTED));
                                }
                            });
                        });
                    });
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
        viewport: egui::ViewportBuilder::default().with_title("Sixth Star").with_inner_size([900.0, 960.0]).with_min_inner_size([760.0, 600.0]),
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
    fn settings_lines_are_read_from_batch_and_plain_forms() {
        let got = super::parse_settings("@echo off\nrem a note\nset \"VICTORY_A=1,2\"\nVICTORY_B=x\n# c\n:: d\n");
        assert_eq!(got, vec![("VICTORY_A".into(), "1,2".into()), ("VICTORY_B".into(), "x".into())]);
    }
}
