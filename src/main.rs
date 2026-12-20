#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::f32::consts::TAU;
use std::sync::Arc;

use chrono::Utc;
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Stroke};

mod gfx;
mod settings;

// ---- Scene geometry shared with the shader (world units, y up) ----
/// Height on the tube of 0 % and 100 %.
const Y0: f32 = 0.5;
const Y1: f32 = 3.8;
const TUBE_R: f32 = 1.05;
const RING_R: f32 = 1.19;
const CLOCK_Y: f32 = 4.85;
const CLOCK_R: f32 = 2.0;
const PILL_C: [f32; 3] = [-1.75, 0.30, 2.3];
const PILL_HL: f32 = 0.62;
const PILL_R: f32 = 0.30;
/// Azimuth (from the camera-facing side) of the percent scale etched on the tube.
const TICK_AZ: f32 = 0.50;

const CAM_RO: [f32; 3] = [0.0, 3.0, 12.5];
const CAM_TA: [f32; 3] = [0.0, 2.8, 0.0];
const CAM_FOCAL: f32 = 1.7;

const WEEK_SECS: f64 = 7.0 * 24.0 * 3600.0;

fn shader_defines() -> String {
    format!(
        "#define Y0 {Y0:.4}\n#define Y1 {Y1:.4}\n#define TUBE_R {TUBE_R:.4}\n#define RING_R {RING_R:.4}\n\
         #define CLOCK_Y {CLOCK_Y:.4}\n#define CLOCK_R {CLOCK_R:.4}\n\
         #define PILL_C vec3({:.4}, {:.4}, {:.4})\n#define PILL_HL {PILL_HL:.4}\n#define PILL_R {PILL_R:.4}\n\
         #define TICK_AZ {TICK_AZ:.4}\n",
        PILL_C[0], PILL_C[1], PILL_C[2]
    )
}

fn main() -> eframe::Result<()> {
    // `burn-rate gemini` tracks the "gemini" target; with no name, the default one.
    let target = settings::target_name(std::env::args().nth(1).as_deref());
    let title = if target == settings::DEFAULT_TARGET {
        "Burn Rate Tracker".to_owned()
    } else {
        format!("Burn Rate Tracker \u{2013} {target}")
    };
    let icon = load_icon();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1000.0, 760.0])
            .with_min_inner_size([640.0, 520.0])
            .with_title(&title)
            .with_icon(icon),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };

    eframe::run_native(
        "Burn Rate Tracker",
        options,
        Box::new(move |cc| Ok(Box::new(BurnRateApp::new(cc, target)))),
    )
}

struct BurnRateApp {
    user_input: String,
    renderer: Option<Arc<gfx::SceneRenderer>>,
    shader_error: Option<String>,
    /// Smoothed animation state.
    fill_vis: f32,
    tgt_smooth: f32,
    ahead_mix: f32,
    clock_vis: f32,
    focus: f32,
    /// Which named target this window tracks (`burn-rate gemini`).
    target: String,
    reset: settings::ResetTime,
    panel: settings::SettingsPanel,
    panel_glass: [f32; 5],
}

impl BurnRateApp {
    fn new(cc: &eframe::CreationContext<'_>, target: String) -> Self {
        cc.egui_ctx.set_visuals(egui::Visuals::dark());
        install_font(&cc.egui_ctx);

        let (renderer, shader_error) = match cc.gl.as_ref() {
            Some(gl) => match gfx::SceneRenderer::new(gl, &shader_defines()) {
                Ok(r) => (Some(Arc::new(r)), None),
                Err(e) => {
                    eprintln!("{e}");
                    (None, Some(e))
                }
            },
            None => (None, Some("No OpenGL context available.".to_owned())),
        };

        let reset = settings::ResetTime::load(&target);
        Self {
            panel: settings::SettingsPanel::new(&reset, &target),
            target,
            reset,
            panel_glass: [0.0; 5],
            // BURN_RATE_INPUT pre-fills the field (handy for screenshots and testing).
            user_input: std::env::var("BURN_RATE_INPUT").unwrap_or_default(),
            renderer,
            shader_error,
            fill_vis: 0.0,
            tgt_smooth: 0.0,
            ahead_mix: 0.0,
            clock_vis: 0.0,
            focus: 0.0,
        }
    }
}

/// Load the app icon and convert it to egui::IconData for the window icon.
/// The bytes are embedded at compile time so the icon works no matter where
/// the executable is launched from (the working directory is not the repo).
fn load_icon() -> Arc<egui::IconData> {
    let icon = image::load_from_memory(include_bytes!("../burn-rate.ico"))
        .ok()
        .map(|img| {
            let rgba = img.into_rgba8();
            egui::IconData {
                width: rgba.width(),
                height: rgba.height(),
                rgba: rgba.into_raw(),
            }
        });
    Arc::new(icon.unwrap_or_else(egui::IconData::default))
}

/// Use Bahnschrift (ships with Windows) for a cleaner, more technical look.
fn install_font(ctx: &egui::Context) {
    let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\bahnschrift.ttf") else {
        return;
    };
    let mut fonts = egui::FontDefinitions::default();
    fonts
        .font_data
        .insert("bahnschrift".to_owned(), Arc::new(egui::FontData::from_owned(bytes)));
    if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
        family.insert(0, "bahnschrift".to_owned());
    }
    ctx.set_fonts(fonts);
}

// ------------------------------------------------------------ camera ----

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn normalize(a: [f32; 3]) -> [f32; 3] {
    let l = dot(a, a).sqrt();
    [a[0] / l, a[1] / l, a[2] / l]
}

/// Mirrors the ray setup in `scene.frag`, so overlay text lands on the 3D geometry.
struct Camera {
    rect: Rect,
    focal: f32,
    rt: [f32; 3],
    up: [f32; 3],
    fw: [f32; 3],
}

impl Camera {
    fn new(rect: Rect) -> Self {
        let fw = normalize(sub(CAM_TA, CAM_RO));
        let rt = normalize(cross(fw, [0.0, 1.0, 0.0]));
        let up = cross(rt, fw);
        // Zoom out on narrow windows so the clock ring and pill stay in view.
        let focal = CAM_FOCAL * (rect.aspect_ratio() / 1.2).min(1.0);
        Self { rect, focal, rt, up, fw }
    }

    /// Screen position of a world point, and how many points one world unit spans there.
    fn project(&self, p: [f32; 3]) -> (Pos2, f32) {
        let v = sub(p, CAM_RO);
        let z = dot(v, self.fw).max(0.01);
        let h = self.rect.height();
        let c = self.rect.center();
        let pos = egui::pos2(
            c.x + self.focal * dot(v, self.rt) / z * h,
            c.y - self.focal * dot(v, self.up) / z * h,
        );
        (pos, self.focal * h / z)
    }
}

// ----------------------------------------------------------- drawing ----

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [lerp(a[0], b[0], t), lerp(a[1], b[1], t), lerp(a[2], b[2], t)]
}
fn rgb(c: [f32; 3], alpha: f32) -> Color32 {
    let a = alpha.clamp(0.0, 1.0);
    Color32::from_rgba_unmultiplied(
        (c[0].clamp(0.0, 1.0) * 255.0) as u8,
        (c[1].clamp(0.0, 1.0) * 255.0) as u8,
        (c[2].clamp(0.0, 1.0) * 255.0) as u8,
        (a * 255.0) as u8,
    )
}
/// A light, readable tint of the accent colour.
fn hot(accent: [f32; 3], alpha: f32) -> Color32 {
    rgb(lerp3(accent, [1.0, 1.0, 1.0], 0.72), alpha)
}

/// Soft halo behind a piece of text.
fn text_halo(p: &egui::Painter, pos: Pos2, anchor: Align2, text: &str, font: FontId, glow: [f32; 3], strength: f32) {
    let radius = (font.size * 0.09).max(1.0);
    for (r, a) in [(radius * 2.2, 0.05), (radius, 0.11)] {
        for i in 0..8 {
            let ang = i as f32 / 8.0 * TAU;
            let off = egui::vec2(ang.cos(), ang.sin()) * r;
            p.text(pos + off, anchor, text, font.clone(), rgb(glow, a * strength));
        }
    }
}

fn glow_text(p: &egui::Painter, pos: Pos2, anchor: Align2, text: &str, font: FontId, core: Color32, glow: [f32; 3], strength: f32) -> Rect {
    text_halo(p, pos, anchor, text, font.clone(), glow, strength);
    p.text(pos, anchor, text, font, core)
}

fn spaced(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for (i, ch) in s.chars().enumerate() {
        if i > 0 {
            out.push('\u{2009}');
        }
        out.push(ch);
    }
    out
}

fn fmt_pct(v: f64) -> String {
    let s = format!("{v:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    format!("{s}%")
}

fn fmt_duration(secs: i64) -> String {
    let (d, h, m) = (secs / 86400, (secs / 3600) % 24, (secs / 60) % 60);
    if d > 0 {
        format!("{d}d {h}h {m}m")
    } else {
        format!("{h}h {m}m")
    }
}

const IDLE: [f32; 3] = [1.0, 0.50, 0.14];
const RED: [f32; 3] = [1.0, 0.13, 0.10];
const GREEN: [f32; 3] = [0.12, 1.0, 0.42];
const DIM: Color32 = Color32::from_rgb(140, 158, 178);

impl eframe::App for BurnRateApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Plasma, lightning and cinders never stop moving.
        ctx.request_repaint();
        if std::env::var_os("BURN_RATE_FPS").is_some() {
            let (t, dt) = ctx.input(|i| (i.time, i.unstable_dt));
            if t.fract() < dt as f64 {
                eprintln!("frame time {:.1} ms", dt * 1000.0);
            }
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let (time, dt) = ctx.input(|i| (i.time, i.stable_dt.min(0.1)));

        let now = Utc::now();
        let current = self.reset.burn_rate(now);
        let parsed = parse_percentage(&self.user_input);
        let invalid = parsed.is_none() && !self.user_input.trim().is_empty();
        let ahead = parsed.is_some_and(|tv| tv > current);

        // ---- animation state ----
        let ease = 1.0 - (-dt * 6.0).exp();
        if let Some(tv) = parsed {
            let goal = (tv as f32 / 100.0).clamp(0.0, 1.0);
            if self.fill_vis < 0.02 {
                self.tgt_smooth = goal;
            }
            self.tgt_smooth += (goal - self.tgt_smooth) * ease;
        }
        let goal = |on: bool| if on { 1.0 } else { 0.0 };
        self.fill_vis += (goal(parsed.is_some()) - self.fill_vis) * ease;
        self.ahead_mix += (goal(ahead) - self.ahead_mix) * ease;
        self.clock_vis += (goal(ahead) - self.clock_vis) * (1.0 - (-dt * 4.0).exp());
        let accent = lerp3(IDLE, lerp3(GREEN, RED, self.ahead_mix), self.fill_vis);

        // Countdown until the schedule catches up with the usage entered.
        let remaining = parsed.map_or(0.0, |tv| ((tv - current) * WEEK_SECS / 100.0).max(0.0));
        let whole = (remaining.floor() as i64).min(99 * 3600 + 59 * 60 + 59);
        let hms = [(whole / 3600) as f32, ((whole / 60) % 60) as f32, (whole % 60) as f32];

        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| {
            let rect = ui.max_rect();
            let cam = Camera::new(rect);
            let painter = ui.painter().clone();
            let cur01 = (current / 100.0) as f32;

            // ---- the 3D scene ----
            painter.rect_filled(rect, 0.0, Color32::from_rgb(5, 7, 10));
            if let Some(renderer) = self.renderer.clone() {
                let ppp = ctx.pixels_per_point();
                let uniforms = gfx::Uniforms {
                    res: [rect.width() * ppp, rect.height() * ppp],
                    time: (time % 4096.0) as f32,
                    ro: CAM_RO,
                    ta: CAM_TA,
                    focal: cam.focal,
                    cur: cur01,
                    tgt: self.tgt_smooth,
                    fill: self.fill_vis,
                    clock: self.clock_vis,
                    accent,
                    hms,
                    sec_frac: remaining.fract() as f32,
                    focus: self.focus,
                    panel: self.panel_glass,
                };
                painter.add(egui::PaintCallback {
                    rect,
                    callback: Arc::new(eframe::egui_glow::CallbackFn::new(move |_info, p| {
                        renderer.paint(p.gl(), &uniforms);
                    })),
                });
            }
            if let Some(err) = &self.shader_error {
                painter.text(
                    rect.left_bottom() + egui::vec2(16.0, -16.0),
                    Align2::LEFT_BOTTOM,
                    format!("3D renderer unavailable:\n{err}"),
                    FontId::monospace(11.0),
                    Color32::from_rgb(255, 120, 120),
                );
            }

            // Scene labels step back while the settings panel is up.
            let mut painter = painter;
            painter.set_opacity(1.0 - 0.93 * self.panel_glass[4]);

            let y_of = |f: f32| lerp(Y0, Y1, f);
            let y_cur = y_of(cur01);
            let y_tgt = lerp(y_cur, y_of(self.tgt_smooth), self.fill_vis);

            // ---- percent scale on the tube ----
            for i in 0..=10 {
                let az = TICK_AZ + 0.055;
                let (pos, _) = cam.project([TUBE_R * az.sin(), y_of(i as f32 / 10.0), TUBE_R * az.cos()]);
                let lit = i as f32 / 10.0 <= cur01;
                let col = if lit { hot(accent, 0.85) } else { Color32::from_rgba_unmultiplied(190, 205, 225, 130) };
                painter.text(pos, Align2::LEFT_CENTER, format!("{}%", i * 10), FontId::proportional(10.0), col);
            }

            // ---- callouts for the two rings ----
            let (a_cur, _) = cam.project([RING_R + 0.12, y_cur, 0.0]);
            let (a_tgt, _) = cam.project([RING_R + 0.12, y_tgt, 0.0]);
            let mut label_cur_y = a_cur.y;
            let mut label_tgt_y = a_tgt.y;
            let min_gap = 22.0;
            if self.fill_vis > 0.02 && (label_cur_y - label_tgt_y).abs() < min_gap {
                let push = (min_gap - (label_cur_y - label_tgt_y).abs()) * 0.5;
                let dir = if a_tgt.y <= a_cur.y { 1.0 } else { -1.0 };
                label_cur_y += push * dir;
                label_tgt_y -= push * dir;
            }
            let callout = |anchor: Pos2, label_y: f32, text: &str, alpha: f32| {
                let line = Stroke::new(1.0, hot(accent, 0.65 * alpha));
                let elbow = egui::pos2(anchor.x + 26.0, label_y);
                let end = egui::pos2(anchor.x + 44.0, label_y);
                painter.circle_filled(anchor, 2.5, hot(accent, alpha));
                painter.line_segment([anchor, elbow], line);
                painter.line_segment([elbow, end], line);
                glow_text(
                    &painter,
                    end + egui::vec2(8.0, 0.0),
                    Align2::LEFT_CENTER,
                    text,
                    FontId::proportional(14.0),
                    hot(accent, alpha),
                    accent,
                    alpha,
                );
            };
            callout(a_cur, label_cur_y, &format!("{current:.2}%  SCHEDULE"), 1.0);
            if let Some(tv) = parsed {
                let alpha = self.fill_vis;
                callout(a_tgt, label_tgt_y, &format!("{}  YOUR USAGE", fmt_pct(tv)), alpha);

                // boxed verdict between the two
                let diff = tv - current;
                let verdict = if diff > 0.0 {
                    format!("AHEAD  +{diff:.2}%")
                } else if diff < 0.0 {
                    format!("BEHIND  \u{2212}{:.2}%", diff.abs())
                } else {
                    "ON TRACK".to_owned()
                };
                let (top, bottom) = (label_cur_y.min(label_tgt_y), label_cur_y.max(label_tgt_y));
                let y = if bottom - top > 58.0 { (top + bottom) * 0.5 } else { top - 30.0 };
                let font = FontId::proportional(13.0);
                let galley = painter.layout_no_wrap(verdict, font, hot(accent, alpha));
                let pos = egui::pos2(a_cur.x.max(a_tgt.x) + 60.0, y - galley.size().y * 0.5);
                let frame = Rect::from_min_size(pos, galley.size()).expand2(egui::vec2(9.0, 5.0));
                painter.rect_filled(frame, 4.0, rgb(accent, 0.13 * alpha));
                painter.rect_stroke(frame, 4.0, Stroke::new(1.0, rgb(accent, 0.8 * alpha)), egui::StrokeKind::Inside);
                painter.galley(pos, galley, Color32::WHITE);
            }

            // ---- countdown ring captions ----
            if self.clock_vis > 0.03 {
                let alpha = ((self.clock_vis - 0.5) * 2.0).clamp(0.0, 1.0);
                let clock_y = CLOCK_Y + (1.0 - self.clock_vis) * 0.9;
                let r = CLOCK_R + 0.04;
                for (k, name) in [(-1.0_f32, "HOURS"), (0.0, "MINUTES"), (1.0, "SECONDS")] {
                    let az = k * TAU / 8.0;
                    let (pos, _) = cam.project([r * az.sin(), clock_y - 0.285, r * az.cos()]);
                    painter.text(pos, Align2::CENTER_CENTER, spaced(name), FontId::proportional(9.0), hot(accent, 0.9 * alpha));
                }
                let (pos, _) = cam.project([0.0, clock_y + 0.60, CLOCK_R]);
                painter.text(
                    pos,
                    Align2::CENTER_CENTER,
                    spaced("UNTIL THE SCHEDULE CATCHES UP"),
                    FontId::proportional(10.0),
                    hot(accent, 0.75 * alpha),
                );
            }

            // ---- heads-up readout, top left ----
            let origin = rect.left_top() + egui::vec2(28.0, 24.0);
            let heading = if self.target == settings::DEFAULT_TARGET {
                spaced("BURN RATE")
            } else {
                spaced(&format!("BURN RATE  \u{00B7}  {}", self.target.to_uppercase()))
            };
            painter.text(origin, Align2::LEFT_TOP, heading, FontId::proportional(13.0), DIM);
            let big = glow_text(
                &painter,
                origin + egui::vec2(-2.0, 20.0),
                Align2::LEFT_TOP,
                &format!("{current:.2}%"),
                FontId::proportional(46.0),
                hot(accent, 1.0),
                accent,
                1.0,
            );
            let to_reset = self.reset.seconds_to_reset(now);
            let sub_pos = egui::pos2(origin.x, big.bottom() + 4.0);
            painter.text(
                sub_pos,
                Align2::LEFT_TOP,
                format!("of the week elapsed  \u{00B7}  resets in {}", fmt_duration(to_reset)),
                FontId::proportional(12.5),
                DIM,
            );
            if invalid {
                painter.text(
                    sub_pos + egui::vec2(0.0, 22.0),
                    Align2::LEFT_TOP,
                    "Enter a percentage from 0 to 100.",
                    FontId::proportional(13.5),
                    Color32::from_rgb(255, 150, 130),
                );
            }

            // ---- the input, sitting inside the glass pill ----
            let (pill_c, pill_scale) = cam.project(PILL_C);
            let pill = Rect::from_center_size(
                pill_c,
                egui::vec2(2.0 * (PILL_HL + PILL_R * 0.35) * pill_scale, 2.0 * PILL_R * pill_scale * 0.92),
            );
            let font = FontId::proportional((pill.height() * 0.56).max(12.0));
            if self.user_input.is_empty() {
                painter.text(pill.center(), Align2::CENTER_CENTER, "your usage %", FontId::proportional(font.size * 0.52), hot(accent, 0.55));
            } else {
                text_halo(&painter, pill.center(), Align2::CENTER_CENTER, &self.user_input, font.clone(), accent, 1.0);
            }
            painter.text(
                egui::pos2(pill.center().x, pill.top() - 9.0),
                Align2::CENTER_BOTTOM,
                spaced("ENTER YOUR USAGE"),
                FontId::proportional(9.5),
                hot(accent, 0.7),
            );
            let mut text = self.user_input.clone();
            let edit = egui::TextEdit::singleline(&mut text)
                .frame(egui::Frame::NONE)
                .background_color(Color32::TRANSPARENT)
                .margin(egui::Margin::ZERO)
                .font(font)
                .text_color(hot(accent, 1.0))
                .align(Align2::CENTER_CENTER)
                .char_limit(7)
                .desired_width(pill.width());
            let resp = ui.put(pill, edit);
            text.retain(|ch| ch.is_ascii_digit() || ch == '.' || ch == '%');
            self.user_input = text;
            // Typing anywhere should land in it, unless the settings panel is up.
            if self.panel.open {
                resp.surrender_focus();
            } else if !resp.has_focus() {
                resp.request_focus();
            }
            self.focus += (goal(resp.has_focus()) - self.focus) * ease;

            // ---- settings: gear button and the reset-time panel ----
            // The shader paints the glass slab one frame later, from this rect.
            let glass = self.panel.show(ui, rect, &mut self.reset, accent, dt);
            let h = rect.height();
            self.panel_glass = [
                (glass.rect.center().x - rect.center().x) / h,
                (rect.center().y - glass.rect.center().y) / h,
                glass.rect.width() * 0.5 / h,
                glass.rect.height() * 0.5 / h,
                glass.vis,
            ];
        });
    }
}

fn parse_percentage(input: &str) -> Option<f64> {
    let cleaned = input.trim().replace('%', "").replace(" ", "");
    cleaned.parse::<f64>().ok().filter(|v| (0.0..=100.0).contains(v))
}
