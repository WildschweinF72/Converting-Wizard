#![cfg_attr(windows, windows_subsystem = "windows")]

mod ffmpeg;
mod paths;
mod target;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use eframe::egui::{self, Color32, RichText, Rounding, Stroke};
use ffmpeg::{Conversion, Status, Tool};
use target::{Kind, Target};

const BG: Color32 = Color32::from_rgb(15, 17, 20);
const PANEL: Color32 = Color32::from_rgb(23, 26, 30);
const LINE: Color32 = Color32::from_rgb(38, 43, 49);
const ACCENT: Color32 = Color32::from_rgb(20, 200, 180);
const INK: Color32 = Color32::from_rgb(8, 22, 20);
const TEXT: Color32 = Color32::from_rgb(232, 236, 239);
const MUTED: Color32 = Color32::from_rgb(125, 135, 144);
const OK: Color32 = Color32::from_rgb(70, 200, 120);
const ERR: Color32 = Color32::from_rgb(224, 96, 96);
const WARN: Color32 = Color32::from_rgb(216, 165, 48);
const OFF: Color32 = Color32::from_rgb(31, 35, 40);

#[derive(Clone)]
enum State {
    Waiting,
    Running,
    Done { bytes: u64, seconds: f64 },
    Skipped(String),
    Failed(String),
}

struct Job {
    input: PathBuf,
    output: PathBuf,
    state: State,
}

impl Job {
    fn name(&self) -> String {
        self.input
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.input.display().to_string())
    }

    fn detail(&self) -> (String, Color32) {
        match &self.state {
            State::Waiting => ("queued".to_string(), MUTED),
            State::Running => ("converting".to_string(), ACCENT),
            State::Done { bytes, seconds } => (format!("{} · {seconds:.2} s", size(*bytes)), OK),
            State::Skipped(reason) => (format!("skipped · {reason}"), WARN),
            State::Failed(message) => (format!("error · {message}"), ERR),
        }
    }
}

struct Row {
    input: PathBuf,
    name: String,
    output: String,
    detail: String,
    color: Color32,
}

struct App {
    jobs: Arc<Mutex<Vec<Job>>>,
    target: Target,
    quality: u8,
    out_dir: Option<PathBuf>,
    overwrite: bool,
    running: Arc<AtomicBool>,
    message: Option<(String, Color32)>,
    ready: bool,
    last_dir: Option<PathBuf>,
    thumbs: HashMap<PathBuf, egui::TextureHandle>,
    requests: Sender<PathBuf>,
    finished: Receiver<(PathBuf, Option<egui::ColorImage>)>,
    pending: usize,
}

impl App {
    fn new(context: &eframe::CreationContext<'_>) -> App {
        style(&context.egui_ctx);
        let (requests, jobs) = mpsc::channel::<PathBuf>();
        let (ready, finished) = mpsc::channel::<(PathBuf, Option<egui::ColorImage>)>();
        std::thread::spawn(move || {
            let tool = Tool::find().ok();
            while let Ok(path) = jobs.recv() {
                let image = tool
                    .as_ref()
                    .and_then(|tool| ffmpeg::thumbnail(tool, &path))
                    .map(|bytes| {
                        egui::ColorImage::from_rgba_unmultiplied(
                            [ffmpeg::THUMB, ffmpeg::THUMB],
                            &bytes,
                        )
                    });
                if ready.send((path, image)).is_err() {
                    break;
                }
            }
        });
        App {
            jobs: Arc::new(Mutex::new(Vec::new())),
            target: Target::Mp4,
            quality: 80,
            out_dir: None,
            overwrite: true,
            running: Arc::new(AtomicBool::new(false)),
            message: None,
            ready: Tool::find().is_ok(),
            last_dir: None,
            thumbs: HashMap::new(),
            requests,
            finished,
            pending: 0,
        }
    }

    fn add(&mut self, paths: Vec<PathBuf>) {
        let mut files = Vec::new();
        for path in paths {
            if path.is_dir() {
                scan(&path, &mut files);
            } else if path.is_file() {
                files.push(path);
            }
        }
        if files.is_empty() {
            return;
        }
        let mut jobs = self.jobs.lock().unwrap_or_else(|error| error.into_inner());
        let mut known: HashSet<PathBuf> = jobs.iter().map(|job| job.input.clone()).collect();
        for file in files {
            if !known.insert(file.clone()) {
                continue;
            }
            if Kind::from_path(&file) == Some(Kind::Image) {
                self.pending += 1;
                if self.requests.send(file.clone()).is_err() {
                    self.pending -= 1;
                }
            }
            jobs.push(Job {
                output: file.clone(),
                input: file,
                state: State::Waiting,
            });
        }
        drop(jobs);
        self.refresh();
        self.message = None;
    }

    fn refresh(&self) {
        let mut jobs = self.jobs.lock().unwrap_or_else(|error| error.into_inner());
        let multiple = jobs.len() > 1;
        for job in jobs.iter_mut() {
            job.output = paths::resolve(&job.input, self.out_dir.as_deref(), self.target, multiple);
            job.state = State::Waiting;
        }
    }

    fn start(&mut self, context: &egui::Context) {
        if self.running.load(Ordering::SeqCst) {
            return;
        }
        let mut work: Vec<(usize, Conversion)> = Vec::new();
        let mut blocked = 0usize;
        {
            let mut jobs = self.jobs.lock().unwrap_or_else(|error| error.into_inner());
            if jobs.is_empty() {
                self.message = Some(("Add files first.".to_string(), ERR));
                return;
            }
            let multiple = jobs.len() > 1;
            let mut outputs: HashSet<PathBuf> = HashSet::new();
            for (index, job) in jobs.iter_mut().enumerate() {
                let output =
                    paths::resolve(&job.input, self.out_dir.as_deref(), self.target, multiple);
                job.output = output.clone();
                if output == job.input {
                    job.state = State::Failed("target would replace the source file".to_string());
                    blocked += 1;
                    continue;
                }
                if !outputs.insert(output.clone()) {
                    job.state = State::Failed("another file writes the same target".to_string());
                    blocked += 1;
                    continue;
                }
                job.state = State::Waiting;
                work.push((
                    index,
                    Conversion {
                        input: job.input.clone(),
                        output,
                        target: self.target,
                        source: Kind::from_path(&job.input),
                        quality: self.quality,
                    },
                ));
            }
            if work.is_empty() {
                self.message = Some((
                    "No file can be converted with these settings.".to_string(),
                    ERR,
                ));
                return;
            }
            self.message =
                (blocked > 0).then(|| (format!("{blocked} file(s) will be skipped"), WARN));
            self.last_dir = self.out_dir.clone().or_else(|| {
                jobs.first()
                    .and_then(|job| job.output.parent().map(Path::to_path_buf))
            });
        }
        self.running.store(true, Ordering::SeqCst);

        let jobs = Arc::clone(&self.jobs);
        let running = Arc::clone(&self.running);
        let context = context.clone();
        let work = Arc::new(work);
        let force = self.overwrite;
        std::thread::spawn(move || {
            let tool = match Tool::find() {
                Ok(tool) => tool,
                Err(message) => {
                    let mut jobs = jobs.lock().unwrap_or_else(|error| error.into_inner());
                    for (index, _) in work.iter() {
                        jobs[*index].state = State::Failed(message.clone());
                    }
                    drop(jobs);
                    stop(&running, &context);
                    return;
                }
            };
            let next = AtomicUsize::new(0);
            let workers = std::thread::available_parallelism()
                .map(|value| value.get())
                .unwrap_or(2)
                .clamp(1, 4)
                .min(work.len());
            std::thread::scope(|scope| {
                for _ in 0..workers {
                    scope.spawn(|| loop {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        let entry = match work.get(index) {
                            Some(entry) => entry,
                            None => break,
                        };
                        set(&jobs, entry.0, State::Running);
                        context.request_repaint();
                        let state = match ffmpeg::convert(&tool, &entry.1, force) {
                            Status::Done { bytes, seconds } => State::Done { bytes, seconds },
                            Status::Skipped(reason) => State::Skipped(reason),
                            Status::Failed(message) => State::Failed(message),
                        };
                        set(&jobs, entry.0, state);
                        context.request_repaint();
                    });
                }
            });
            stop(&running, &context);
        });
    }

    fn rows(&self) -> Vec<Row> {
        let jobs = self.jobs.lock().unwrap_or_else(|error| error.into_inner());
        jobs.iter()
            .map(|job| {
                let (detail, color) = job.detail();
                Row {
                    input: job.input.clone(),
                    name: job.name(),
                    output: trim(&job.output.display().to_string()),
                    detail,
                    color,
                }
            })
            .collect()
    }

    fn counts(&self) -> (usize, usize, usize, usize) {
        let jobs = self.jobs.lock().unwrap_or_else(|error| error.into_inner());
        let mut done = 0;
        let mut skipped = 0;
        let mut failed = 0;
        for job in jobs.iter() {
            match job.state {
                State::Done { .. } => done += 1,
                State::Skipped(_) => skipped += 1,
                State::Failed(_) => failed += 1,
                _ => {}
            }
        }
        (jobs.len(), done, skipped, failed)
    }

    fn header(&self, context: &egui::Context) {
        egui::TopBottomPanel::top("header")
            .frame(egui::Frame::none().fill(BG).inner_margin(egui::Margin {
                left: 20.0,
                right: 20.0,
                top: 16.0,
                bottom: 0.0,
            }))
            .show(context, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("CONVERTING WIZARD")
                            .size(15.0)
                            .strong()
                            .color(TEXT),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (text, color) = if self.ready {
                            ("ffmpeg ready", OK)
                        } else {
                            ("ffmpeg missing", ERR)
                        };
                        ui.label(RichText::new(text).size(12.0).color(color));
                    });
                });
                ui.add_space(12.0);
                line(ui);
            });
    }

    fn files(&mut self, ui: &mut egui::Ui) {
        let rows = self.rows();
        ui.horizontal(|ui| {
            ui.label(RichText::new("FILES").size(12.0).strong().color(MUTED));
            ui.label(
                RichText::new(rows.len().to_string())
                    .size(12.0)
                    .color(MUTED),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if text_button(ui, "clear") && !rows.is_empty() {
                    if let Ok(mut jobs) = self.jobs.lock() {
                        jobs.clear();
                    }
                    self.thumbs.clear();
                    self.refresh();
                    self.message = None;
                }
                if text_button(ui, "add") {
                    if let Some(files) = rfd::FileDialog::new().pick_files() {
                        self.add(files);
                    }
                }
            });
        });
        ui.add_space(12.0);
        if rows.is_empty() {
            if let Some(files) = drop_zone(ui) {
                self.add(files);
            }
            return;
        }
        let mut remove = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (index, row) in rows.iter().enumerate() {
                    ui.horizontal(|ui| {
                        if Kind::from_path(&row.input) == Some(Kind::Image) {
                            match self.thumbs.get(&row.input) {
                                Some(texture) => {
                                    ui.image(egui::load::SizedTexture::new(
                                        texture.id(),
                                        egui::vec2(42.0, 42.0),
                                    ));
                                }
                                None => {
                                    let (rect, _) = ui.allocate_exact_size(
                                        egui::vec2(42.0, 42.0),
                                        egui::Sense::hover(),
                                    );
                                    ui.painter().rect_filled(rect, Rounding::same(3.0), OFF);
                                }
                            }
                        }
                        ui.vertical(|ui| {
                            ui.label(RichText::new(row.name.as_str()).size(14.0).color(TEXT));
                            ui.label(RichText::new(row.output.as_str()).size(12.0).color(MUTED));
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let button =
                                egui::Button::new(RichText::new("×").size(16.0).color(MUTED))
                                    .frame(false)
                                    .min_size(egui::vec2(20.0, 20.0));
                            if ui.add(button).clicked() {
                                remove = Some(index);
                            }
                            ui.label(
                                RichText::new(row.detail.as_str())
                                    .size(12.0)
                                    .color(row.color),
                            );
                        });
                    });
                    ui.add_space(9.0);
                }
            });
        if let Some(index) = remove {
            if let Ok(mut jobs) = self.jobs.lock() {
                if index < jobs.len() {
                    jobs.remove(index);
                }
            }
            self.refresh();
            self.message = None;
        }
    }

    fn settings(&mut self, ui: &mut egui::Ui) {
        section(ui, "FORMAT");
        for kind in Kind::ALL {
            ui.label(
                RichText::new(kind.label().to_uppercase())
                    .size(11.5)
                    .color(MUTED),
            );
            ui.horizontal_wrapped(|ui| {
                for target in Target::ALL
                    .iter()
                    .copied()
                    .filter(|item| item.kind() == kind)
                {
                    let selected = self.target == target;
                    if chip(ui, target.extension().to_uppercase(), selected) && !selected {
                        self.target = target;
                        self.refresh();
                    }
                }
            });
            ui.add_space(12.0);
        }
        section(ui, &format!("QUALITY  {}", self.quality));
        ui.add(egui::Slider::new(&mut self.quality, 0..=100).show_value(false));
        ui.add_space(16.0);
        section(ui, "OUTPUT");
        let folder = match &self.out_dir {
            Some(folder) => trim(&folder.display().to_string()),
            None => "next to the source file".to_string(),
        };
        ui.label(RichText::new(folder).size(12.5).color(TEXT));
        ui.horizontal(|ui| {
            if text_button(ui, "change") {
                if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                    self.out_dir = Some(folder);
                    self.refresh();
                }
            }
            if self.out_dir.is_some() && text_button(ui, "reset") {
                self.out_dir = None;
                self.refresh();
            }
        });
        ui.add_space(12.0);
        ui.checkbox(
            &mut self.overwrite,
            RichText::new("Overwrite existing files")
                .size(13.0)
                .color(TEXT),
        );
    }

    fn actions(&mut self, context: &egui::Context) {
        let (total, done, skipped, failed) = self.counts();
        let running = self.running.load(Ordering::SeqCst);
        egui::TopBottomPanel::bottom("actions")
            .frame(egui::Frame::none().fill(BG).inner_margin(egui::Margin {
                left: 20.0,
                right: 20.0,
                top: 0.0,
                bottom: 12.0,
            }))
            .show(context, |ui| {
                line(ui);
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    let enabled = !running && total > 0;
                    let button = egui::Button::new(
                        RichText::new(if running { "Converting" } else { "Convert" })
                            .size(15.0)
                            .color(if enabled || running { INK } else { MUTED }),
                    )
                    .fill(if enabled || running { ACCENT } else { OFF })
                    .rounding(Rounding::same(4.0))
                    .min_size(egui::vec2(172.0, 40.0));
                    if ui.add_enabled(enabled, button).clicked() {
                        self.start(context);
                    }
                    if running {
                        let touched = done + skipped + failed;
                        let fraction = if total == 0 {
                            0.0
                        } else {
                            touched as f32 / total as f32
                        };
                        bar(ui, fraction);
                        ui.label(
                            RichText::new(format!("{touched}/{total}"))
                                .size(12.0)
                                .color(MUTED),
                        );
                        context.request_repaint_after(Duration::from_millis(120));
                    }
                    if let Some(folder) = self.last_dir.clone() {
                        if text_button(ui, "open folder") {
                            open(&folder);
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new("WildschweinF").size(11.5).color(LINE));
                        if !running && done + skipped + failed > 0 {
                            ui.label(
                                RichText::new(format!(
                                    "{done} done · {skipped} skipped · {failed} failed"
                                ))
                                .size(12.0)
                                .color(MUTED),
                            );
                        }
                    });
                });
                if let Some((message, color)) = &self.message {
                    ui.add_space(9.0);
                    ui.label(RichText::new(message.as_str()).size(12.5).color(*color));
                }
            });
    }
}

impl eframe::App for App {
    fn update(&mut self, context: &egui::Context, _frame: &mut eframe::Frame) {
        while let Ok((path, image)) = self.finished.try_recv() {
            self.pending = self.pending.saturating_sub(1);
            if let Some(image) = image {
                let name = format!("thumb-{}", self.thumbs.len());
                let handle = context.load_texture(name, image, egui::TextureOptions::LINEAR);
                self.thumbs.insert(path, handle);
            }
        }
        if self.pending > 0 {
            context.request_repaint_after(Duration::from_millis(120));
        }
        if !self.running.load(Ordering::SeqCst) {
            let dropped: Vec<PathBuf> = context.input(|input| {
                input
                    .raw
                    .dropped_files
                    .iter()
                    .filter_map(|file| file.path.clone())
                    .collect()
            });
            if !dropped.is_empty() {
                self.add(dropped);
            }
        }
        self.header(context);
        self.actions(context);
        egui::SidePanel::right("settings")
            .resizable(false)
            .exact_width(360.0)
            .frame(
                egui::Frame::none()
                    .fill(PANEL)
                    .inner_margin(egui::Margin::same(20.0)),
            )
            .show(context, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| self.settings(ui));
            });
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(BG).inner_margin(egui::Margin {
                left: 20.0,
                right: 20.0,
                top: 14.0,
                bottom: 14.0,
            }))
            .show(context, |ui| self.files(ui));
    }
}

fn set(jobs: &Mutex<Vec<Job>>, index: usize, state: State) {
    let mut jobs = jobs.lock().unwrap_or_else(|error| error.into_inner());
    if let Some(job) = jobs.get_mut(index) {
        job.state = state;
    }
}

fn stop(running: &AtomicBool, context: &egui::Context) {
    running.store(false, Ordering::SeqCst);
    context.request_repaint();
}

fn section(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).size(11.5).strong().color(MUTED));
    ui.add_space(9.0);
}

fn text_button(ui: &mut egui::Ui, text: &str) -> bool {
    ui.add(
        egui::Button::new(RichText::new(text).size(12.5).color(MUTED))
            .frame(false)
            .min_size(egui::vec2(0.0, 20.0)),
    )
    .clicked()
}

fn chip(ui: &mut egui::Ui, text: String, selected: bool) -> bool {
    let button =
        egui::Button::new(
            RichText::new(text)
                .size(12.0)
                .color(if selected { INK } else { TEXT }),
        )
        .fill(if selected { ACCENT } else { OFF })
        .rounding(Rounding::same(3.0))
        .min_size(egui::vec2(52.0, 29.0));
    ui.add(button).clicked()
}

fn bar(ui: &mut egui::Ui, fraction: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(184.0, 6.0), egui::Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, Rounding::same(2.0), OFF);
    let mut filled = rect;
    filled.set_width(rect.width() * fraction.clamp(0.0, 1.0));
    painter.rect_filled(filled, Rounding::same(2.0), ACCENT);
}

fn line(ui: &mut egui::Ui) {
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, Rounding::ZERO, LINE);
}

fn drop_zone(ui: &mut egui::Ui) -> Option<Vec<PathBuf>> {
    let size = egui::vec2(ui.available_width(), 230.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let hot = response.hovered();
    let painter = ui.painter();
    painter.rect_filled(rect, Rounding::same(4.0), PANEL);
    painter.rect_stroke(
        rect,
        Rounding::same(4.0),
        Stroke::new(1.0_f32, if hot { ACCENT } else { LINE }),
    );
    let corner = if hot { ACCENT } else { MUTED };
    for (x, y, dx, dy) in [
        (rect.left(), rect.top(), 1.0, 1.0),
        (rect.right(), rect.top(), -1.0, 1.0),
        (rect.left(), rect.bottom(), 1.0, -1.0),
        (rect.right(), rect.bottom(), -1.0, -1.0),
    ] {
        let point = egui::pos2(x, y);
        painter.line_segment(
            [point, point + egui::vec2(20.0 * dx, 0.0)],
            Stroke::new(2.0_f32, corner),
        );
        painter.line_segment(
            [point, point + egui::vec2(0.0, 20.0 * dy)],
            Stroke::new(2.0_f32, corner),
        );
    }
    painter.text(
        rect.center() + egui::vec2(0.0, -8.0),
        egui::Align2::CENTER_CENTER,
        "Drop files or folders",
        egui::FontId::proportional(15.0),
        TEXT,
    );
    painter.text(
        rect.center() + egui::vec2(0.0, 16.0),
        egui::Align2::CENTER_CENTER,
        "or click to choose",
        egui::FontId::proportional(12.0),
        MUTED,
    );
    if response.clicked() {
        return rfd::FileDialog::new().pick_files();
    }
    None
}

fn scan(folder: &Path, files: &mut Vec<PathBuf>) {
    let entries = match std::fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(_) => return,
    };
    let mut children: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    children.sort();
    for child in children {
        if child.is_dir() {
            scan(&child, files);
        } else if Kind::from_path(&child).is_some() {
            files.push(child);
        }
    }
}

fn open(folder: &Path) {
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("explorer").arg(folder).spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(folder).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(folder).spawn();
}

fn trim(text: &str) -> String {
    if text.chars().count() <= 54 {
        return text.to_string();
    }
    let tail: String = text
        .chars()
        .rev()
        .take(50)
        .collect::<Vec<char>>()
        .into_iter()
        .rev()
        .collect();
    format!("…{tail}")
}

fn size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

fn style(context: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = BG;
    visuals.window_fill = PANEL;
    visuals.extreme_bg_color = Color32::from_rgb(12, 14, 17);
    visuals.override_text_color = Some(TEXT);
    visuals.selection.bg_fill = ACCENT;
    visuals.selection.stroke = Stroke::new(1.0_f32, INK);
    visuals.widgets.noninteractive.bg_fill = PANEL;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, LINE);
    visuals.widgets.noninteractive.rounding = Rounding::same(3.0);
    visuals.widgets.inactive.rounding = Rounding::same(3.0);
    visuals.widgets.hovered.rounding = Rounding::same(3.0);
    visuals.widgets.active.rounding = Rounding::same(3.0);
    visuals.widgets.inactive.bg_fill = OFF;
    visuals.widgets.inactive.weak_bg_fill = OFF;
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(40, 46, 52);
    visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(40, 46, 52);
    visuals.widgets.active.bg_fill = ACCENT;
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, INK);
    visuals.slider_trailing_fill = true;
    context.set_visuals(visuals);
    let mut style = (*context.style()).clone();
    style.spacing.item_spacing = egui::vec2(10.0, 7.0);
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    style
        .text_styles
        .insert(egui::TextStyle::Heading, egui::FontId::proportional(17.0));
    style
        .text_styles
        .insert(egui::TextStyle::Body, egui::FontId::proportional(15.0));
    style
        .text_styles
        .insert(egui::TextStyle::Button, egui::FontId::proportional(14.0));
    style
        .text_styles
        .insert(egui::TextStyle::Small, egui::FontId::proportional(12.0));
    context.set_style(style);
}

fn main() -> eframe::Result<()> {
    let icon = egui::IconData {
        rgba: include_bytes!("../icon/window.rgba").to_vec(),
        width: 64,
        height: 64,
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1020.0, 700.0])
            .with_min_inner_size([860.0, 620.0])
            .with_title("Converting Wizard")
            .with_icon(Arc::new(icon)),
        ..Default::default()
    };
    eframe::run_native(
        "Converting Wizard",
        options,
        Box::new(|context| Box::new(App::new(context)) as Box<dyn eframe::App>),
    )
}
