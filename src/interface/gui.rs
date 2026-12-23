//! GUI front-end — launched with `rustwave-cli --gui`.
//!
//! Drag any file onto the window:
//!   • WAV  → decoded, output saved with the ORIGINAL filename next to the binary
//!   • Other → encoded to `<stem>_encoded.wav` next to the binary

use super::daemon;
use crate::transports::audio;
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

use eframe::egui::{self, Color32, CornerRadius, FontId, Pos2, Rect, Stroke, Vec2};

#[derive(Clone, Copy)]
enum Action {
    Encode,
    Decode,
}

impl Action {
    fn for_path(path: &Path) -> Self {
        if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("wav"))
        {
            Self::Decode
        } else {
            Self::Encode
        }
    }

    const fn label(self) -> &'static str {
        match self {
            Self::Encode => "Encoding",
            Self::Decode => "Decoding",
        }
    }

    fn process(
        self,
        path: &Path,
        directory: &Path,
        on_progress: impl Fn(f32),
    ) -> Result<PathBuf, String> {
        match self {
            Self::Decode => audio::decode_file_progress(path, None, Some(directory), on_progress)
                .map(|file| file.path),
            Self::Encode => {
                let output = directory.join(audio::encoded_name(path));
                audio::encode_file_progress(path, &output, on_progress).map(|_| output)
            }
        }
    }
}

enum State {
    Idle,
    Processing {
        filename: String,
        action: Action,
        progress: Arc<AtomicU32>,
        rx: mpsc::Receiver<Result<PathBuf, String>>,
    },
    Done {
        action: Action,
        output: PathBuf,
    },
    Failed(String),
}

// ─── App ─────────────────────────────────────────────────────────────────────

pub struct AfskGui {
    state: State,
}

impl AfskGui {
    #[must_use]
    pub const fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        Self { state: State::Idle }
    }

    fn start_processing(&mut self, path: PathBuf, ctx: egui::Context) {
        let action = Action::for_path(&path);
        let filename = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();

        let progress = Arc::new(AtomicU32::new(0));
        let (tx, rx) = mpsc::channel::<Result<PathBuf, String>>();

        let binary_dir = super::executable_directory();

        let worker_progress = Arc::clone(&progress);
        let result = thread::Builder::new()
            .name("rustwave-codec".into())
            .spawn(move || {
                let on_progress = |value: f32| {
                    worker_progress.store(value.to_bits(), Ordering::Relaxed);
                    ctx.request_repaint_after(Duration::from_millis(16));
                };
                let outcome = action.process(&path, &binary_dir, on_progress);

                // The receiver is gone if the window closed while processing.
                if tx.send(outcome).is_ok() {
                    ctx.request_repaint();
                }
            });
        if let Err(e) = result {
            self.state = State::Failed(e.to_string());
            return;
        }

        self.state = State::Processing {
            filename,
            action,
            progress,
            rx,
        };
    }

    /// Poll the worker channel and advance state if the worker has finished.
    fn poll_worker(&mut self) {
        if let State::Processing { rx, action, .. } = &self.state {
            self.state = match rx.try_recv() {
                Ok(Ok(output)) => State::Done {
                    action: *action,
                    output,
                },
                Ok(Err(e)) => State::Failed(e),
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => {
                    State::Failed("codec worker stopped".into())
                }
            };
        }
    }

    /// Draw the drop zone and its current contents.
    fn draw_zone(
        &self,
        ui: &mut egui::Ui,
        zone_size: Vec2,
        hovering: bool,
        accent: Color32,
        bg_panel: Color32,
        dim_text: Color32,
    ) {
        ui.vertical_centered(|ui| {
            let (rect, _) = ui.allocate_exact_size(zone_size, egui::Sense::hover());

            let fill = if hovering {
                Color32::from_rgba_premultiplied(100, 145, 235, 15)
            } else {
                bg_panel
            };
            let border = if hovering {
                accent
            } else {
                Color32::from_rgb(50, 55, 75)
            };

            ui.painter().rect_filled(rect, CornerRadius::same(10), fill);
            dashed_border(ui.painter(), rect, Stroke::new(1.5_f32, border));

            match &self.state {
                State::Idle => draw_idle(ui.painter(), rect, hovering, accent, dim_text),
                State::Processing {
                    filename,
                    action,
                    progress,
                    ..
                } => {
                    let v = f32::from_bits(progress.load(Ordering::Relaxed));
                    draw_processing(
                        ui.painter(),
                        rect,
                        action.label(),
                        filename,
                        v,
                        accent,
                        dim_text,
                    );
                }
                State::Done { action, output } => {
                    draw_result(
                        ui.painter(),
                        rect,
                        true,
                        &format!("{} complete", action.label()),
                        &output.to_string_lossy(),
                        accent,
                        dim_text,
                    );
                }
                State::Failed(err) => {
                    draw_result(
                        ui.painter(),
                        rect,
                        false,
                        "Error",
                        err,
                        Color32::from_rgb(220, 85, 85),
                        dim_text,
                    );
                }
            }
        });
    }
}

// ─── eframe::App ─────────────────────────────────────────────────────────────

impl eframe::App for AfskGui {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.poll_worker();
        let ctx = ui.ctx();

        // Extract only the path to avoid cloning the entire Vec<DroppedFile> every frame.
        let dropped_path: Option<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .first()
                .map(|file| file.path().to_path_buf())
        });
        if let Some(p) = dropped_path
            && !matches!(self.state, State::Processing { .. })
        {
            self.start_processing(p, ctx.clone());
        }

        if matches!(self.state, State::Processing { .. }) {
            ctx.request_repaint_after(Duration::from_millis(16));
        }

        let hovering = ctx.input(|i| !i.raw.hovered_files.is_empty());
        let bg_dark = Color32::from_rgb(15, 15, 20);
        let bg_panel = Color32::from_rgb(22, 22, 30);
        let accent = Color32::from_rgb(100, 145, 235);
        let dim_text = Color32::from_rgb(100, 105, 130);

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(bg_dark))
            .show(ui, |ui| {
                let avail = ui.available_size();
                ui.add_space(18.0);
                ui.vertical_centered(|ui| {
                    // egui Vec2 addition; no panic risk
                    ui.painter().text(
                        ui.next_widget_position() + Vec2::new(avail.x / 2.0, 0.0),
                        egui::Align2::CENTER_TOP,
                        "RustWave",
                        FontId::proportional(20.0),
                        Color32::from_rgb(170, 175, 200),
                    );
                    ui.add_space(24.0);
                });

                let zone_size = Vec2::new((avail.x - 40.0).max(240.0), (avail.y - 90.0).max(160.0));
                self.draw_zone(ui, zone_size, hovering, accent, bg_panel, dim_text);
            });
    }
}

// ─── Drawing helpers ─────────────────────────────────────────────────────────

fn draw_idle(painter: &egui::Painter, zone: Rect, hovering: bool, accent: Color32, dim: Color32) {
    let cx = zone.center().x;
    let cy = zone.center().y;

    let heading = if hovering {
        "Release to process"
    } else {
        "Drop a file here"
    };
    let heading_color = if hovering {
        accent
    } else {
        Color32::from_rgb(210, 215, 230)
    };

    {
        painter.text(
            Pos2::new(cx, cy - 28.0),
            egui::Align2::CENTER_CENTER,
            heading,
            FontId::proportional(18.0),
            heading_color,
        );
        painter.text(
            Pos2::new(cx, cy + 8.0),
            egui::Align2::CENTER_CENTER,
            "WAV  →  restores original file + extension",
            FontId::proportional(12.5),
            dim,
        );
        painter.text(
            Pos2::new(cx, cy + 25.0),
            egui::Align2::CENTER_CENTER,
            "Other  →  encode to .wav",
            FontId::proportional(12.5),
            dim,
        );
        painter.text(
            Pos2::new(cx, zone.max.y - 18.0),
            egui::Align2::CENTER_CENTER,
            "Output saved next to the binary",
            FontId::proportional(11.0),
            Color32::from_rgb(60, 65, 85),
        );
    }
}

fn draw_processing(
    painter: &egui::Painter,
    zone: Rect,
    action: &str,
    filename: &str,
    progress: f32,
    accent: Color32,
    dim: Color32,
) {
    let cx = zone.center().x;
    let cy = zone.center().y;

    painter.text(
        Pos2::new(cx, cy - 40.0),
        egui::Align2::CENTER_CENTER,
        action,
        FontId::proportional(15.0),
        accent,
    );
    painter.text(
        Pos2::new(cx, cy - 20.0),
        egui::Align2::CENTER_CENTER,
        filename,
        FontId::proportional(12.5),
        Color32::from_rgb(180, 185, 205),
    );

    let bar_w = (zone.width() - 70.0).max(80.0);
    let bar_rect = Rect::from_center_size(Pos2::new(cx, cy + 8.0), Vec2::new(bar_w, 10.0));
    painter.rect_filled(
        bar_rect,
        CornerRadius::same(5),
        Color32::from_rgb(35, 37, 52),
    );

    let filled_w = (bar_rect.width() * progress.clamp(0.0, 1.0)).max(0.0);
    if filled_w >= 1.0 {
        let filled = Rect::from_min_size(bar_rect.min, Vec2::new(filled_w, bar_rect.height()));
        painter.rect_filled(filled, CornerRadius::same(5), accent);
    }

    painter.text(
        Pos2::new(cx, cy + 28.0),
        egui::Align2::CENTER_CENTER,
        format!("{:.0}%", progress * 100.0),
        FontId::proportional(12.5),
        dim,
    );
}

fn draw_result(
    painter: &egui::Painter,
    zone: Rect,
    success: bool,
    label: &str,
    detail: &str,
    color: Color32,
    dim: Color32,
) {
    let cx = zone.center().x;
    let cy = zone.center().y;

    painter.text(
        Pos2::new(cx, cy - 32.0),
        egui::Align2::CENTER_CENTER,
        if success { "✓" } else { "✗" },
        FontId::proportional(30.0),
        color,
    );
    painter.text(
        Pos2::new(cx, cy + 6.0),
        egui::Align2::CENTER_CENTER,
        label,
        FontId::proportional(15.0),
        color,
    );

    // Truncate to last ~max_chars characters, safely respecting UTF-8 boundaries.
    let display = if detail.chars().count() > 55 {
        let tail = detail
            .char_indices()
            .rev()
            .nth(53)
            .and_then(|(start, _)| detail.get(start..))
            .unwrap_or(detail);
        std::borrow::Cow::Owned(format!("…{tail}"))
    } else {
        std::borrow::Cow::Borrowed(detail)
    };
    painter.text(
        Pos2::new(cx, cy + 28.0),
        egui::Align2::CENTER_CENTER,
        display,
        FontId::monospace(11.0),
        Color32::from_rgb(155, 160, 185),
    );

    painter.text(
        Pos2::new(cx, zone.max.y - 18.0),
        egui::Align2::CENTER_CENTER,
        "Drop another file to continue",
        FontId::proportional(11.0),
        dim,
    );
}

fn dashed_border(painter: &egui::Painter, rect: Rect, stroke: Stroke) {
    let r = 10.0_f32;
    let mut shapes = Vec::new();
    let mut seg = |from: Pos2, to: Pos2| {
        egui::Shape::dashed_line_many(&[from, to], stroke, 8.0, 5.0, &mut shapes);
    };

    seg(
        Pos2::new(rect.min.x + r, rect.min.y),
        Pos2::new(rect.max.x - r, rect.min.y),
    );
    seg(
        Pos2::new(rect.min.x + r, rect.max.y),
        Pos2::new(rect.max.x - r, rect.max.y),
    );
    seg(
        Pos2::new(rect.min.x, rect.min.y + r),
        Pos2::new(rect.min.x, rect.max.y - r),
    );
    seg(
        Pos2::new(rect.max.x, rect.min.y + r),
        Pos2::new(rect.max.x, rect.max.y - r),
    );
    painter.extend(shapes);
}

// ─── Entry point ─────────────────────────────────────────────────────────────

/// Launch the GUI and its background broadcast API server.
///
/// # Errors
///
/// Returns an error if the native GUI runtime cannot be started.
pub fn run() -> eframe::Result<()> {
    daemon::start_gui_server();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([480.0, 340.0])
            .with_min_inner_size([360.0, 260.0])
            .with_title("RustWave")
            .with_drag_and_drop(true),
        ..Default::default()
    };

    eframe::run_native(
        "RustWave",
        options,
        Box::new(|cc| Ok(Box::new(AfskGui::new(cc)) as Box<dyn eframe::App>)),
    )
}

#[cfg(test)]
mod tests {
    use super::Action;
    use std::{cell::Cell, fs};

    #[test]
    fn drop_round_trip_preserves_local_files() -> Result<(), String> {
        let source = crate::test_directory().map_err(|e| e.to_string())?;
        let output = crate::test_directory().map_err(|e| e.to_string())?;
        let input = source.join("sample.bin");
        fs::write(&input, b"RustWave").map_err(|e| e.to_string())?;
        let progress = Cell::new(0.0);
        let wav = Action::for_path(&input).process(&input, &output, |value| progress.set(value))?;
        assert_eq!(wav, output.join("sample_encoded.wav"));
        assert!((progress.get() - 1.0).abs() < f32::EPSILON);

        let decode = Action::for_path(&wav);
        let restored = decode.process(&wav, &output, |_| {})?;
        assert_eq!(restored, output.join("sample.bin"));
        assert_eq!(fs::read(&restored).map_err(|e| e.to_string())?, b"RustWave");
        fs::write(&restored, b"local changes").map_err(|e| e.to_string())?;
        assert!(decode.process(&wav, &output, |_| {}).is_err());
        assert_eq!(
            fs::read(restored).map_err(|e| e.to_string())?,
            b"local changes"
        );
        Ok(())
    }
}
