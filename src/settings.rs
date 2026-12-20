//! The weekly reset time: its model, where it is stored, and the glass
//! settings panel (rotary dials for day, minute and second; a clock face for
//! the hour) used to change it.

use std::f32::consts::{PI, TAU};
use std::collections::BTreeMap;
use std::path::PathBuf;

use chrono::{DateTime, Datelike, Local, NaiveDateTime, NaiveTime, Utc};
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke};

use crate::{glow_text, hot, rgb, spaced, DIM};

const DAY_NAMES: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
const DAY_SHORT: [&str; 7] = ["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"];

/// The target used when the app is started without a name.
pub const DEFAULT_TARGET: &str = "default";

/// Normalises a target name from the command line (`burn-rate gemini`).
pub fn target_name(arg: Option<&str>) -> String {
    let name: String = arg
        .unwrap_or_default()
        .trim()
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | ' '))
        .collect();
    if name.is_empty() { DEFAULT_TARGET.to_owned() } else { name }
}

/// When the weekly budget resets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResetTime {
    /// 0 = Sunday .. 6 = Saturday.
    pub weekday: u32,
    /// 0..=23.
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
    /// Interpret the time in the computer's time zone instead of UTC.
    pub local: bool,
}

impl Default for ResetTime {
    /// Wednesday 3:30 pm, UTC.
    fn default() -> Self {
        Self { weekday: 3, hour: 15, minute: 30, second: 0, local: false }
    }
}

impl ResetTime {
    fn path() -> Option<PathBuf> {
        let base = std::env::var_os("LOCALAPPDATA")?;
        Some(PathBuf::from(base).join("BurnRate").join("settings.ini"))
    }

    /// Every saved target, by name. The file is an ini with one `[name]` section each.
    fn load_all() -> BTreeMap<String, ResetTime> {
        let mut all = BTreeMap::new();
        let Some(text) = Self::path().and_then(|p| std::fs::read_to_string(p).ok()) else {
            return all;
        };
        let mut section = DEFAULT_TARGET.to_owned();
        for line in text.lines() {
            let line = line.trim();
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                section = target_name(Some(name));
                continue;
            }
            let Some((key, value)) = line.split_once('=') else { continue };
            let value = value.trim();
            let num = |max: u32| value.parse::<u32>().ok().filter(|v| *v <= max);
            // Anything missing or malformed keeps its default.
            let rt: &mut ResetTime = all.entry(section.clone()).or_default();
            match key.trim() {
                "weekday" => rt.weekday = num(6).unwrap_or(rt.weekday),
                "hour" => rt.hour = num(23).unwrap_or(rt.hour),
                "minute" => rt.minute = num(59).unwrap_or(rt.minute),
                "second" => rt.second = num(59).unwrap_or(rt.second),
                "zone" => rt.local = value.eq_ignore_ascii_case("local"),
                _ => {}
            }
        }
        all
    }

    /// The reset time saved for `target`, or Wednesday 3:30 pm if it has none yet.
    pub fn load(target: &str) -> Self {
        Self::load_all().get(target).copied().unwrap_or_default()
    }

    /// Saves this as `target`'s reset time, leaving the other targets as they are.
    pub fn save(&self, target: &str) -> std::io::Result<()> {
        let Some(path) = Self::path() else { return Ok(()) };
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut all = Self::load_all();
        all.insert(target.to_owned(), *self);
        let mut text = String::from(
            "# Burn Rate Tracker: when each target's weekly budget resets.\n\
             # One [section] per target (`burn-rate gemini` uses [gemini]).\n\
             # weekday: 0 = Sunday .. 6 = Saturday; hour is 24-hour; zone is utc or local\n",
        );
        for (name, rt) in &all {
            text.push_str(&format!(
                "\n[{name}]\nweekday={}\nhour={}\nminute={}\nsecond={}\nzone={}\n",
                rt.weekday,
                rt.hour,
                rt.minute,
                rt.second,
                if rt.local { "local" } else { "utc" }
            ));
        }
        std::fs::write(path, text)
    }

    fn hour12(&self) -> u32 {
        match self.hour % 12 {
            0 => 12,
            h => h,
        }
    }

    fn is_pm(&self) -> bool {
        self.hour >= 12
    }

    fn set_hour12(&mut self, hour12: u32, pm: bool) {
        self.hour = hour12 % 12 + if pm { 12 } else { 0 };
    }

    fn describe(&self) -> String {
        format!(
            "Resets every {} at {}:{:02}:{:02} {} {}",
            DAY_NAMES[self.weekday as usize],
            self.hour12(),
            self.minute,
            self.second,
            if self.is_pm() { "PM" } else { "AM" },
            if self.local { "local time" } else { "UTC" }
        )
    }

    /// "Now" and the most recent reset, both in the zone the setting uses.
    fn now_and_start(&self, now: DateTime<Utc>) -> (NaiveDateTime, NaiveDateTime) {
        let now = if self.local { now.with_timezone(&Local).naive_local() } else { now.naive_utc() };
        let time = NaiveTime::from_hms_opt(self.hour, self.minute, self.second).unwrap_or_default();
        let days_back = (now.weekday().num_days_from_sunday() + 7 - self.weekday) % 7;
        let mut start = (now.date() - chrono::Duration::days(days_back as i64)).and_time(time);
        if start > now {
            start -= chrono::Duration::weeks(1);
        }
        (now, start)
    }

    /// Percent of the week elapsed since the last reset.
    pub fn burn_rate(&self, now: DateTime<Utc>) -> f64 {
        let (now, start) = self.now_and_start(now);
        let elapsed = now.signed_duration_since(start).num_milliseconds() as f64;
        (elapsed / chrono::Duration::weeks(1).num_milliseconds() as f64 * 100.0).clamp(0.0, 100.0)
    }

    pub fn seconds_to_reset(&self, now: DateTime<Utc>) -> i64 {
        let (now, start) = self.now_and_start(now);
        (start + chrono::Duration::weeks(1)).signed_duration_since(now).num_seconds().max(0)
    }
}

// ------------------------------------------------------------ panel ----

/// Where the panel is on screen, for the shader to paint the glass slab.
pub struct PanelGlass {
    pub rect: Rect,
    pub vis: f32,
}

pub struct SettingsPanel {
    pub open: bool,
    vis: f32,
    /// Animated rotation of each rotary dial, in items.
    day_pos: f32,
    minute_pos: f32,
    second_pos: f32,
    saved: ResetTime,
    target: String,
}

impl SettingsPanel {
    pub fn new(rt: &ResetTime, target: &str) -> Self {
        Self {
            open: std::env::var_os("BURN_RATE_SETTINGS").is_some(),
            vis: 0.0,
            day_pos: rt.weekday as f32,
            minute_pos: rt.minute as f32,
            second_pos: rt.second as f32,
            saved: *rt,
            target: target.to_owned(),
        }
    }

    /// Draws the gear button and, when open, the panel. Edits `rt` in place and saves it.
    pub fn show(&mut self, ui: &mut egui::Ui, rect: Rect, rt: &mut ResetTime, accent: [f32; 3], dt: f32) -> PanelGlass {
        let painter = ui.painter().clone();
        let ease = 1.0 - (-dt * 9.0).exp();
        self.vis += (if self.open { 1.0 } else { 0.0 } - self.vis) * ease;
        let a = self.vis;

        // ---- gear button, top right ----
        let gear_c = rect.right_top() + egui::vec2(-40.0, 40.0);
        let gear = ui.interact(Rect::from_center_size(gear_c, egui::vec2(40.0, 40.0)), ui.scope_id().with("gear"), Sense::click());
        let lit = if gear.hovered() || self.open { 1.0 } else { 0.55 };
        painter.circle_filled(gear_c, 17.0, rgb(accent, 0.05 + 0.08 * lit));
        painter.circle_stroke(gear_c, 17.0, Stroke::new(1.2, hot(accent, 0.35 + 0.5 * lit)));
        let spin = a * 1.2;
        for i in 0..8 {
            let ang = i as f32 / 8.0 * TAU + spin;
            let dir = egui::vec2(ang.cos(), ang.sin());
            painter.line_segment([gear_c + dir * 6.0, gear_c + dir * 10.5], Stroke::new(3.0, hot(accent, lit)));
        }
        painter.circle_stroke(gear_c, 6.0, Stroke::new(2.2, hot(accent, lit)));
        if gear.clicked() {
            self.open = !self.open;
        }
        if gear.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }

        // ---- panel ----
        let s = (rect.width() / 880.0).min(rect.height() / 560.0).min(1.0);
        let panel = Rect::from_center_size(rect.center() + egui::vec2(0.0, 6.0), egui::vec2(830.0, 440.0) * s);
        let glass = PanelGlass { rect: panel, vis: a };
        if a < 0.01 {
            return glass;
        }

        if self.open {
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.open = false;
            }
            // Clicking outside closes; clicks on the panel itself go no further.
            let scrim = ui.interact(rect.with_max_y(rect.max.y), ui.scope_id().with("scrim"), Sense::click());
            let body = ui.interact(panel, ui.scope_id().with("panel"), Sense::click());
            if scrim.clicked() && !body.hovered() && !gear.hovered() {
                self.open = false;
            }
        }
        let live = self.open;

        painter.text(
            egui::pos2(panel.center().x, panel.top() + 30.0 * s),
            Align2::CENTER_CENTER,
            if self.target == DEFAULT_TARGET {
                spaced("WEEKLY RESET")
            } else {
                spaced(&format!("WEEKLY RESET  \u{00B7}  {}", self.target.to_uppercase()))
            },
            FontId::proportional(15.0 * s),
            hot(accent, a),
        );

        let radius = 80.0 * s;
        let cy = panel.top() + 200.0 * s;
        let cx = |i: f32| panel.center().x + (i - 1.5) * 198.0 * s;
        let caption = |x: f32, text: &str| {
            painter.text(
                egui::pos2(x, cy - radius - 26.0 * s),
                Align2::CENTER_CENTER,
                spaced(text),
                FontId::proportional(10.5 * s),
                DIM.gamma_multiply(a),
            );
        };

        // day
        caption(cx(0.0), "DAY");
        let mut day = rt.weekday as usize;
        rotary(ui, "day", egui::pos2(cx(0.0), cy), radius, s, a, live, accent, dt, 7, &mut day, &mut self.day_pos, |i| {
            Some(DAY_SHORT[i].to_owned())
        }, DAY_SHORT[rt.weekday as usize].to_owned());
        rt.weekday = day as u32;

        // hour: a clock face, plus AM / PM
        caption(cx(1.0), "HOUR");
        hour_face(ui, egui::pos2(cx(1.0), cy), radius, s, a, live, accent, rt);

        // minute, second
        caption(cx(2.0), "MINUTE");
        let mut minute = rt.minute as usize;
        rotary(ui, "minute", egui::pos2(cx(2.0), cy), radius, s, a, live, accent, dt, 60, &mut minute, &mut self.minute_pos, |i| {
            (i % 5 == 0).then(|| format!("{i:02}"))
        }, format!("{:02}", rt.minute));
        rt.minute = minute as u32;

        caption(cx(3.0), "SECOND");
        let mut second = rt.second as usize;
        rotary(ui, "second", egui::pos2(cx(3.0), cy), radius, s, a, live, accent, dt, 60, &mut second, &mut self.second_pos, |i| {
            (i % 5 == 0).then(|| format!("{i:02}"))
        }, format!("{:02}", rt.second));
        rt.second = second as u32;

        // ---- bottom row: zone, summary, buttons ----
        let by = panel.bottom() - 62.0 * s;
        glow_text(
            &painter,
            egui::pos2(panel.center().x, by - 44.0 * s),
            Align2::CENTER_CENTER,
            &rt.describe(),
            FontId::proportional(15.0 * s),
            hot(accent, a),
            accent,
            a * 0.8,
        );
        let button = egui::vec2(84.0, 30.0) * s;
        let at = |x: f32| Rect::from_center_size(egui::pos2(x, by + 14.0 * s), button);
        let left = panel.left() + 76.0 * s;
        if pill_button(ui, "utc", at(left), "UTC", !rt.local, s, a, live, accent) {
            rt.local = false;
        }
        if pill_button(ui, "local", at(left + 92.0 * s), "LOCAL", rt.local, s, a, live, accent) {
            rt.local = true;
        }
        let right = panel.right() - 76.0 * s;
        if pill_button(ui, "default", at(right - 92.0 * s), "DEFAULT", false, s, a, live, accent) {
            *rt = ResetTime::default();
        }
        if pill_button(ui, "done", at(right), "DONE", true, s, a, live, accent) {
            self.open = false;
        }

        // Persist once the pointer is released, so a drag writes the file once.
        if *rt != self.saved && !ui.input(|i| i.pointer.any_down()) {
            if let Err(err) = rt.save(&self.target) {
                eprintln!("could not save settings: {err}");
            }
            self.saved = *rt;
        }
        glass
    }
}

fn wrap_angle(a: f32) -> f32 {
    (a + PI).rem_euclid(TAU) - PI
}

/// Glass disc shared by every dial.
fn dial_disc(painter: &egui::Painter, c: Pos2, r: f32, a: f32, accent: [f32; 3], lit: f32) {
    painter.circle_filled(c, r, Color32::from_rgba_unmultiplied(170, 205, 240, (10.0 * a) as u8));
    painter.circle_filled(c, r * 0.56, Color32::from_rgba_unmultiplied(0, 0, 0, (70.0 * a) as u8));
    painter.circle_stroke(c, r, Stroke::new(1.4, hot(accent, (0.35 + 0.35 * lit) * a)));
    painter.circle_stroke(c, r * 0.56, Stroke::new(1.0, hot(accent, 0.22 * a)));
    // a sliver of sheen, upper left
    let arc: Vec<Pos2> = (0..14)
        .map(|i| {
            let ang = 3.5 + i as f32 / 13.0 * 0.9;
            c + egui::vec2(ang.cos(), ang.sin()) * (r - 4.0)
        })
        .collect();
    painter.add(egui::Shape::line(arc, Stroke::new(2.0, Color32::from_rgba_unmultiplied(255, 255, 255, (46.0 * a) as u8))));
}

/// A dial of `n` items that is turned (drag, scroll or click an item) until the
/// wanted one sits under the marker at the top.
#[allow(clippy::too_many_arguments)]
fn rotary(
    ui: &mut egui::Ui,
    name: &str,
    c: Pos2,
    r: f32,
    s: f32,
    a: f32,
    live: bool,
    accent: [f32; 3],
    dt: f32,
    n: usize,
    value: &mut usize,
    pos: &mut f32,
    label: impl Fn(usize) -> Option<String>,
    readout: String,
) {
    let painter = ui.painter().clone();
    let step = TAU / n as f32;
    let nf = n as f32;
    let mut hovered = false;
    let mut dragging = false;

    if live {
        let resp = ui.interact(Rect::from_center_size(c, egui::Vec2::splat(r * 2.0)), ui.scope_id().with(name), Sense::click_and_drag());
        hovered = resp.hovered();
        if hovered {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
        }
        if let Some(p) = resp.interact_pointer_pos() {
            if resp.dragged() {
                dragging = true;
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                let before = p - resp.drag_delta() - c;
                let after = p - c;
                if before.length() > 4.0 && after.length() > 4.0 {
                    *pos -= wrap_angle(after.angle() - before.angle()) / step;
                }
            } else if resp.clicked() {
                let v = p - c;
                let offset = (wrap_angle(v.x.atan2(-v.y)) / step).round();
                *pos = pos.round();
                *value = (*pos + offset).rem_euclid(nf) as usize % n;
            }
        }
        if hovered {
            let scroll = ui.input(|i| i.smooth_scroll_delta().y);
            if scroll != 0.0 {
                dragging = true;
                *pos -= scroll / 45.0;
            }
        }
    }
    if dragging {
        *value = pos.round().rem_euclid(nf) as usize % n;
    } else {
        // settle on the selected item, the short way round
        let diff = (*value as f32 - *pos + nf * 0.5).rem_euclid(nf) - nf * 0.5;
        *pos += diff * (1.0 - (-dt * 12.0).exp());
    }
    *pos = pos.rem_euclid(nf);

    dial_disc(&painter, c, r, a, accent, if hovered { 1.0 } else { 0.0 });

    let dense = n > 12;
    for i in 0..n {
        let ang = wrap_angle((i as f32 - *pos) * step);
        let dir = egui::vec2(ang.sin(), -ang.cos());
        let near = (-(ang / step).powi(2) * 1.2).exp(); // 1 under the marker
        let fade = 0.30 + 0.70 * (0.5 + 0.5 * ang.cos()).powf(0.7);
        if dense {
            let long = i % 5 == 0;
            let r0 = r * if long { 0.86 } else { 0.90 };
            painter.line_segment(
                [c + dir * r0, c + dir * (r * 0.955)],
                Stroke::new(if long { 1.6 } else { 1.0 }, hot(accent, (0.25 + 0.75 * near) * fade * a)),
            );
        }
        if let Some(text) = label(i) {
            let at = c + dir * r * if dense { 0.72 } else { 0.77 };
            let font = FontId::proportional((if dense { 10.5 } else { 11.5 } + 2.5 * near) * s);
            if near > 0.5 {
                glow_text(&painter, at, Align2::CENTER_CENTER, &text, font, hot(accent, a), accent, a * near);
            } else {
                painter.text(at, Align2::CENTER_CENTER, text, font, DIM.gamma_multiply((0.35 + 0.65 * fade) * a));
            }
        }
    }

    // marker at the top, and the big readout in the middle
    let tip = c + egui::vec2(0.0, -r + 3.0 * s);
    painter.add(egui::Shape::convex_polygon(
        vec![tip, tip + egui::vec2(-6.0, -10.0) * s, tip + egui::vec2(6.0, -10.0) * s],
        hot(accent, a),
        Stroke::NONE,
    ));
    glow_text(&painter, c, Align2::CENTER_CENTER, &readout, FontId::proportional(24.0 * s), hot(accent, a), accent, a);
}

/// Twelve clickable hours around a face, with AM / PM in the middle.
#[allow(clippy::too_many_arguments)]
fn hour_face(ui: &mut egui::Ui, c: Pos2, r: f32, s: f32, a: f32, live: bool, accent: [f32; 3], rt: &mut ResetTime) {
    let painter = ui.painter().clone();
    dial_disc(&painter, c, r, a, accent, 0.0);
    let selected = rt.hour12();
    for h in 1..=12u32 {
        let ang = h as f32 / 12.0 * TAU;
        let at = c + egui::vec2(ang.sin(), -ang.cos()) * r * 0.78;
        let hit = Rect::from_center_size(at, egui::Vec2::splat(r * 0.36));
        let mut hovered = false;
        if live {
            let resp = ui.interact(hit, ui.scope_id().with(("hour", h)), Sense::click());
            hovered = resp.hovered();
            if hovered {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.clicked() {
                rt.set_hour12(h, rt.is_pm());
            }
        }
        let font = FontId::proportional(13.0 * s);
        if h == selected {
            painter.circle_filled(at, r * 0.17, rgb(accent, 0.30 * a));
            painter.circle_stroke(at, r * 0.17, Stroke::new(1.3, hot(accent, a)));
            glow_text(&painter, at, Align2::CENTER_CENTER, &h.to_string(), font, hot(accent, a), accent, a);
        } else {
            if hovered {
                painter.circle_filled(at, r * 0.17, rgb(accent, 0.14 * a));
            }
            let col = if hovered { hot(accent, a) } else { DIM.gamma_multiply(0.85 * a) };
            painter.text(at, Align2::CENTER_CENTER, h.to_string(), font, col);
        }
    }
    let size = egui::vec2(r * 0.62, r * 0.30);
    for (pm, text, dy) in [(false, "AM", -0.19), (true, "PM", 0.19)] {
        let at = Rect::from_center_size(c + egui::vec2(0.0, dy * r), size);
        if pill_button(ui, text, at, text, rt.is_pm() == pm, s, a, live, accent) {
            rt.set_hour12(rt.hour12(), pm);
        }
    }
}

/// Small glass pill button. Returns true when clicked.
#[allow(clippy::too_many_arguments)]
fn pill_button(ui: &mut egui::Ui, name: &str, rect: Rect, text: &str, selected: bool, s: f32, a: f32, live: bool, accent: [f32; 3]) -> bool {
    let painter = ui.painter().clone();
    let mut hovered = false;
    let mut clicked = false;
    if live {
        let resp = ui.interact(rect, ui.scope_id().with(("pill", name)), Sense::click());
        hovered = resp.hovered();
        clicked = resp.clicked();
        if hovered {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
    }
    let round = rect.height() * 0.5;
    let fill = if selected { 0.30 } else if hovered { 0.16 } else { 0.05 };
    painter.rect_filled(rect, round, rgb(accent, fill * a));
    let edge = if selected || hovered { 0.95 } else { 0.40 };
    painter.rect_stroke(rect, round, Stroke::new(1.2, hot(accent, edge * a)), egui::StrokeKind::Inside);
    let font = FontId::proportional(11.5 * s);
    if selected {
        glow_text(&painter, rect.center(), Align2::CENTER_CENTER, text, font, hot(accent, a), accent, a);
    } else {
        painter.text(rect.center(), Align2::CENTER_CENTER, text, font, hot(accent, (if hovered { 1.0 } else { 0.7 }) * a));
    }
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn default_week_runs_from_wednesday_half_past_three() {
        let rt = ResetTime::default();
        // 2026-12-16 is a Wednesday.
        let at = |d, h, m| Utc.with_ymd_and_hms(2026, 12, d, h, m, 0).unwrap();
        assert!(rt.burn_rate(at(16, 15, 30)).abs() < 1e-9);
        assert!((rt.burn_rate(at(17, 15, 30)) - 100.0 / 7.0).abs() < 1e-9);
        assert!((rt.burn_rate(at(16, 15, 29)) - 100.0).abs() < 0.01);
        assert_eq!(rt.seconds_to_reset(at(23, 15, 29)), 60);
    }

    #[test]
    fn twelve_hour_round_trip() {
        let mut rt = ResetTime::default();
        assert_eq!((rt.hour12(), rt.is_pm()), (3, true));
        rt.set_hour12(12, false);
        assert_eq!(rt.hour, 0);
        rt.set_hour12(12, true);
        assert_eq!(rt.hour, 12);
    }

    #[test]
    fn targets_are_saved_side_by_side() {
        let dir = std::env::temp_dir().join(format!("burn-rate-test-{}", std::process::id()));
        std::env::set_var("LOCALAPPDATA", &dir);
        assert_eq!(ResetTime::load("gemini"), ResetTime::default());
        let gemini = ResetTime { weekday: 1, hour: 9, minute: 5, second: 7, local: true };
        gemini.save("gemini").unwrap();
        let other = ResetTime { weekday: 6, ..ResetTime::default() };
        other.save(DEFAULT_TARGET).unwrap();
        assert_eq!(ResetTime::load("gemini"), gemini);
        assert_eq!(ResetTime::load(DEFAULT_TARGET), other);
        assert_eq!(ResetTime::load("unknown"), ResetTime::default());
        assert_eq!(target_name(Some(" Gemini ")), "gemini");
        assert_eq!(target_name(None), DEFAULT_TARGET);
        let _ = std::fs::remove_dir_all(dir);
    }
}
