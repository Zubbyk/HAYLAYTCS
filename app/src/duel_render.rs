//! E · Arena Glass — рендер 2 POV дуэли 1920×1080 для HAYLAYTCS.
//!
//! Раскладка повторяет выбранный концепт E из `HAYLAYTCS-2pov-demos`:
//! размытый геймплей на фоне, шапка `HAYLAYTCS ARENA`, стеклянные карточки игроков
//! над окнами (HUD не перекрывается), два POV-окна 900×506 в светящихся рамках,
//! компактная колонка `VS` с ромбами убийств и нижний стеклянный таймлайн.
//!
//! Все слои (фон, рамки, карточки, колонка, таймлайн, «УБИТ») рисуются в Rust
//! (ab_glyph + PNG) и накладываются ffmpeg; видео POV маскируются скруглённой маской.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use ab_glyph::{point, Font, FontArc, GlyphId, PxScale, ScaleFont};

use crate::killfeed::FaceitEntry;
use crate::killfeed_render::{decode_png_rgba, write_png_rgba, RgbaImage};
use crate::model::{Highlight, Kill};

const OUT_W: usize = 1920;
const OUT_H: usize = 1080;

const PANEL_W: f32 = 900.0;
const PANEL_H: f32 = 506.0;
const PANEL_R: f32 = 29.0;
const PANEL_L_X: i32 = 12;
const PANEL_R_X: i32 = 1008;
const PANEL_Y: i32 = 246;

const CARD_W: f32 = 464.0;
const CARD_H: f32 = 100.0;
const CARD_Y: i32 = 128;
const CARD_L_X: i32 = 24;
const CARD_R_X: i32 = 1432;

const COL_X: f32 = 902.0;
const COL_Y: f32 = 340.0;
const COL_W: f32 = 116.0;
const COL_H: f32 = 318.0;
const PIPS_X: i32 = 902;
const PIPS_Y: i32 = 488;
const PIPS_W: usize = 116;
const PIPS_H: usize = 32;

const TL_X: i32 = 370;
const TL_Y: i32 = 916;
const TL_W: f32 = 1180.0;
const TL_H: f32 = 124.0;
const TL_BODY_Y: i32 = 964;
const TL_BODY_H: usize = 90;
const LIME: [u8; 3] = [0xC9, 0xFF, 0x2F];
const CYAN: [u8; 3] = [0x2B, 0xE7, 0xFF];
const CORAL: [u8; 3] = [0xFF, 0x5C, 0x5C];
const AMBER: [u8; 3] = [0xFF, 0xB4, 0x3C];
const PINK: [u8; 3] = [0xFF, 0x2E, 0x63];
const WHITE: [u8; 3] = [0xFF, 0xFF, 0xFF];
const INK: [u8; 3] = [0xF8, 0xFB, 0xFF];
const MUT: [u8; 3] = [0xA8, 0xB6, 0xC6];

const UNBOUNDED: &[u8] = include_bytes!("../assets/duel/unbounded-extrabold.ttf");
const ONEST_BOLD: &[u8] = include_bytes!("../assets/killfeed/onest-bold.ttf");
const JB_MONO: &[u8] = include_bytes!("../assets/duel/jbmono-bold.ttf");

/// Правый игрок (жертва) в карточке POV 2; `until` — конец окна показа этого POV.
#[derive(Clone, Debug)]
pub struct DuelSide {
    pub name: String,
    pub sub: String,
    pub until: Option<f64>,
    pub level: Option<i64>,
    pub elo: Option<f64>,
}

/// Событие в нижнем таймлайне (обычно убийство).
#[derive(Clone, Debug)]
pub struct DuelKill {
    pub victim: String,
    pub tag: String,
    pub time: f64,
}

/// Все данные для рендера одной 2 POV дуэли в стиле E · Arena Glass.
#[derive(Clone, Debug)]
pub struct DuelSpec {
    pub map: String,
    pub round: i64,
    pub kind: String,
    pub player: String,
    pub player_level: Option<i64>,
    pub player_elo: Option<f64>,
    pub right: Vec<DuelSide>,
    pub timeline: Vec<DuelKill>,
    pub last_death: Option<f64>,
    pub clutch: i64,
    pub duration: f64,
}

impl DuelSpec {
    fn map_upper(&self) -> String {
        clean_display(&self.map.replace('_', " ").to_uppercase(), 22).replace(' ', "_")
    }

    fn tag(&self) -> String {
        let k = clean_display(&self.kind.to_uppercase(), 10);
        if k.is_empty() {
            "CLIP".to_string()
        } else {
            k
        }
    }

    fn timeline_pill(&self) -> String {
        let tag = self.tag();
        if self.clutch > 0 {
            if tag == "CLUTCH" {
                format!("CLUTCH 1v{}", self.clutch)
            } else {
                format!("{} · CLUTCH 1v{}", tag, self.clutch)
            }
        } else if tag == "FUNNY" {
            "СМЕРТЬ · 2 POV".to_string()
        } else if tag == "DEFUSE" {
            "ДЕФЬЮЗ · 2 POV".to_string()
        } else {
            format!("{} · 2 POV", tag)
        }
    }

    fn timeline_count_label(&self) -> String {
        if self.kind.eq_ignore_ascii_case("FUNNY") {
            return "СМЕРТЬ".to_string();
        }
        if self.kind.eq_ignore_ascii_case("DEFUSE") {
            return "ДЕФЬЮЗ".to_string();
        }
        let n: usize = self.timeline.iter().filter(|k| k.tag != "СМЕРТЬ" && k.victim != "ДЕФЬЮЗ").count().max(self.timeline.len().min(1));
        format!("{} {}", n, plural_kills(n))
    }

    fn column_line1(&self) -> String {
        if self.clutch > 0 {
            format!("CLUTCH 1v{}", self.clutch)
        } else {
            "HIGHLIGHT".to_string()
        }
    }

    fn finish_last(&self) -> Option<f64> {
        self.last_death.filter(|t| t.is_finite() && *t > 0.25)
    }
}

pub fn plural_kills(n: usize) -> &'static str {
    match n % 100 {
        11..=14 => "УБИЙСТВ",
        _ => match n % 10 {
            1 => "УБИЙСТВО",
            2..=4 => "УБИЙСТВА",
            _ => "УБИЙСТВ",
        },
    }
}

/// Уровень и Elo из FACEIT-кэша по SteamID.
pub fn faceit_stats(faceit: &HashMap<String, FaceitEntry>, sid: &str) -> (Option<i64>, Option<f64>) {
    let Some(e) = faceit.get(sid.trim()) else { return (None, None) };
    if e.source.as_deref() == Some("steam") {
        return (None, None);
    }
    let level = e.level.and_then(|v| {
        if v.is_finite() && (1.0..=10.0).contains(&v) {
            Some(v.round() as i64)
        } else {
            None
        }
    });
    let elo = e.elo.filter(|v| v.is_finite() && *v > 0.0);
    (level, elo)
}

/// Таймлайн убийств по тикам (с учётом jump-cut). Для FUNNY/DEFUSE без убийств — одно событие.
pub fn timeline_kills(h: &Highlight) -> Vec<DuelKill> {
    let mut kills: Vec<&Kill> = h.kills.iter().collect();
    kills.sort_by_key(|k| k.tick);
    let mut out: Vec<DuelKill> = vec![];
    for k in kills {
        let Some(t) = crate::fx::clip_time_for_tick(h, k.tick) else { continue };
        let mut tag = String::new();
        for t2 in &k.tags {
            let u = t2.to_uppercase();
            if u == "HS" || u == "SMOKE" || u == "WB" || u == "NS" {
                tag = u;
                break;
            }
        }
        out.push(DuelKill { victim: k.victim.clone(), tag, time: t.max(0.0) });
    }
    out.sort_by(|a, b| a.time.partial_cmp(&b.time).unwrap_or(std::cmp::Ordering::Equal));
    if out.is_empty() {
        if h.kind.eq_ignore_ascii_case("FUNNY") {
            out.push(DuelKill { victim: h.player.clone(), tag: "СМЕРТЬ".into(), time: 0.0 });
        } else if h.kind.eq_ignore_ascii_case("DEFUSE") {
            out.push(DuelKill { victim: "ДЕФЬЮЗ".into(), tag: String::new(), time: 0.0 });
        } else {
            out.push(DuelKill { victim: clean_display(&h.player, 16), tag: "POV".into(), time: 0.0 });
        }
    }
    out.truncate(5);
    out
}

// ============================================================================
// Примитивы рисования (1×, SDF-сглаживание + ab_glyph)
// ============================================================================

struct Fonts {
    display: FontArc,
    bold: FontArc,
    mono: FontArc,
}

impl Fonts {
    fn load() -> Result<Self, String> {
        Ok(Self {
            display: FontArc::try_from_slice(UNBOUNDED).map_err(|_| "шрифт Unbounded не загрузился".to_string())?,
            bold: FontArc::try_from_slice(ONEST_BOLD).map_err(|_| "шрифт Onest не загрузился".to_string())?,
            mono: FontArc::try_from_slice(JB_MONO).map_err(|_| "шрифт JetBrains Mono не загрузился".to_string())?,
        })
    }
}

struct Canvas {
    w: usize,
    h: usize,
    px: Vec<u8>,
}

impl Canvas {
    fn new(w: usize, h: usize) -> Self {
        Self { w, h, px: vec![0u8; w * h * 4] }
    }

    fn save(&self, path: &Path) -> Result<(), String> {
        write_png_rgba(path, self.w as u32, self.h as u32, &self.px)
    }

    #[inline]
    fn blend(&mut self, x: i32, y: i32, color: [u8; 3], alpha: f32) {
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 {
            return;
        }
        let a = alpha.clamp(0.0, 1.0);
        if a <= 0.0005 {
            return;
        }
        let i = (y as usize * self.w + x as usize) * 4;
        let da = self.px[i + 3] as f32 / 255.0;
        let oa = a + da * (1.0 - a);
        if oa <= 0.0005 {
            return;
        }
        for c in 0..3 {
            let sc = color[c] as f32 / 255.0;
            let dc = self.px[i + c] as f32 / 255.0;
            let oc = (sc * a + dc * da * (1.0 - a)) / oa;
            self.px[i + c] = (oc * 255.0).round().clamp(0.0, 255.0) as u8;
        }
        self.px[i + 3] = (oa * 255.0).round().clamp(0.0, 255.0) as u8;
    }

    /// Заливка скруглённого прямоугольника вертикальным градиентом (цвет + альфа сверху/снизу).
    #[allow(clippy::too_many_arguments)]
    fn round_rect_v(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, top: [u8; 3], top_a: f32, bot: [u8; 3], bot_a: f32) {
        let x0 = (x - 1.0).floor() as i32;
        let y0 = (y - 1.0).floor() as i32;
        let x1 = (x + w + 1.0).ceil() as i32;
        let y1 = (y + h + 1.0).ceil() as i32;
        for py in y0..y1 {
            let fy = py as f32 + 0.5;
            let t = ((fy - y) / h.max(1.0)).clamp(0.0, 1.0);
            let col = mix3(top, bot, t);
            let a = top_a + (bot_a - top_a) * t;
            for px in x0..x1 {
                let fx = px as f32 + 0.5;
                let sd = sd_round_rect(fx, fy, x, y, w, h, r);
                let c = (0.5 - sd).clamp(0.0, 1.0);
                if c > 0.0 {
                    self.blend(px, py, col, a * c);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn round_rect_solid(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, color: [u8; 3], alpha: f32) {
        self.round_rect_v(x, y, w, h, r, color, alpha, color, alpha);
    }

    #[allow(clippy::too_many_arguments)]
    fn round_rect_grad_stops(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, stops: &[(f32, [u8; 3], f32)]) {
        let x0 = (x - 1.0).floor() as i32;
        let y0 = (y - 1.0).floor() as i32;
        let x1 = (x + w + 1.0).ceil() as i32;
        let y1 = (y + h + 1.0).ceil() as i32;
        for py in y0..y1 {
            let fy = py as f32 + 0.5;
            let t = ((fy - y) / h.max(1.0)).clamp(0.0, 1.0);
            let (col, a) = sample_stops(stops, t);
            for px in x0..x1 {
                let fx = px as f32 + 0.5;
                let sd = sd_round_rect(fx, fy, x, y, w, h, r);
                let c = (0.5 - sd).clamp(0.0, 1.0);
                if c > 0.0 {
                    self.blend(px, py, col, a * c);
                }
            }
        }
    }

    /// Мягкая тень под скруглённым прямоугольником.
    #[allow(clippy::too_many_arguments)]
    fn shadow(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, spread: f32, alpha: f32) {
        let x0 = (x - spread).floor() as i32;
        let y0 = (y - spread).floor() as i32;
        let x1 = (x + w + spread).ceil() as i32;
        let y1 = (y + h + spread).ceil() as i32;
        for py in y0..y1 {
            let fy = py as f32 + 0.5;
            for px in x0..x1 {
                let fx = px as f32 + 0.5;
                let sd = sd_round_rect(fx, fy, x, y, w, h, r);
                if sd <= 0.0 {
                    continue;
                }
                let t = (1.0 - sd / spread).clamp(0.0, 1.0);
                if t > 0.0 {
                    self.blend(px, py, [0, 0, 0], alpha * t * t);
                }
            }
        }
    }
}

#[inline]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[inline]
fn mix3(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        lerp(a[0] as f32, b[0] as f32, t).round().clamp(0.0, 255.0) as u8,
        lerp(a[1] as f32, b[1] as f32, t).round().clamp(0.0, 255.0) as u8,
        lerp(a[2] as f32, b[2] as f32, t).round().clamp(0.0, 255.0) as u8,
    ]
}

fn sample_stops(stops: &[(f32, [u8; 3], f32)], t: f32) -> ([u8; 3], f32) {
    if stops.is_empty() {
        return ([0, 0, 0], 0.0);
    }
    if t <= stops[0].0 {
        return (stops[0].1, stops[0].2);
    }
    for w in stops.windows(2) {
        let (t0, c0, a0) = w[0];
        let (t1, c1, a1) = w[1];
        if t <= t1 {
            let k = ((t - t0) / (t1 - t0).max(1e-5)).clamp(0.0, 1.0);
            return (mix3(c0, c1, k), lerp(a0, a1, k));
        }
    }
    let last = stops[stops.len() - 1];
    (last.1, last.2)
}

#[inline]
fn sd_round_rect(px: f32, py: f32, x: f32, y: f32, w: f32, h: f32, r: f32) -> f32 {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    let cx = x + w / 2.0;
    let cy = y + h / 2.0;
    let qx = (px - cx).abs() - (w / 2.0 - r);
    let qy = (py - cy).abs() - (h / 2.0 - r);
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r
}

#[inline]
fn sd_circle(px: f32, py: f32, cx: f32, cy: f32, r: f32) -> f32 {
    ((px - cx).powi(2) + (py - cy).powi(2)).sqrt() - r
}

fn point_in_poly(px: f32, py: f32, pts: &[(f32, f32)]) -> bool {
    let mut inside = false;
    let n = pts.len();
    let mut j = n - 1;
    for i in 0..n {
        let (xi, yi) = pts[i];
        let (xj, yj) = pts[j];
        if ((yi > py) != (yj > py)) && (px < (xj - xi) * (py - yi) / (yj - yi) + xi) {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Полигон с 3×3 суперсэмплингом; цвет/альфа берутся из замыкания по координатам.
fn fill_polygon(c: &mut Canvas, pts: &[(f32, f32)], f: &dyn Fn(f32, f32) -> ([u8; 3], f32)) {
    if pts.len() < 3 {
        return;
    }
    let minx = pts.iter().map(|p| p.0).fold(f32::MAX, f32::min).floor() as i32 - 1;
    let maxx = pts.iter().map(|p| p.0).fold(f32::MIN, f32::max).ceil() as i32 + 1;
    let miny = pts.iter().map(|p| p.1).fold(f32::MAX, f32::min).floor() as i32 - 1;
    let maxy = pts.iter().map(|p| p.1).fold(f32::MIN, f32::max).ceil() as i32 + 1;
    let offs = [1.0f32 / 6.0, 0.5, 5.0 / 6.0];
    for y in miny..maxy {
        for x in minx..maxx {
            let mut hits = 0;
            for oy in offs {
                for ox in offs {
                    if point_in_poly(x as f32 + ox, y as f32 + oy, pts) {
                        hits += 1;
                    }
                }
            }
            if hits > 0 {
                let (col, a) = f(x as f32 + 0.5, y as f32 + 0.5);
                c.blend(x, y, col, a * hits as f32 / 9.0);
            }
        }
    }
}

/// Обводка полигона (расстояние до рёбер, AA по 3×3).
fn stroke_polygon(c: &mut Canvas, pts: &[(f32, f32)], thickness: f32, color: [u8; 3], alpha: f32) {
    if pts.len() < 3 {
        return;
    }
    let pad = thickness + 1.0;
    let minx = pts.iter().map(|p| p.0).fold(f32::MAX, f32::min).floor() as i32 - 2;
    let maxx = pts.iter().map(|p| p.0).fold(f32::MIN, f32::max).ceil() as i32 + 2;
    let miny = pts.iter().map(|p| p.1).fold(f32::MAX, f32::min).floor() as i32 - 2;
    let maxy = pts.iter().map(|p| p.1).fold(f32::MIN, f32::max).ceil() as i32 + 2;
    let offs = [1.0f32 / 6.0, 0.5, 5.0 / 6.0];
    for y in miny..maxy {
        for x in minx..maxx {
            let mut hits = 0;
            for oy in offs {
                for ox in offs {
                    let px = x as f32 + ox;
                    let py = y as f32 + oy;
                    if !point_in_poly(px, py, pts) {
                        continue;
                    }
                    let mut dmin = f32::MAX;
                    for i in 0..pts.len() {
                        let a = pts[i];
                        let b = pts[(i + 1) % pts.len()];
                        let dx = b.0 - a.0;
                        let dy = b.1 - a.1;
                        let l2 = dx * dx + dy * dy;
                        let t = if l2 > 1e-6 { (((px - a.0) * dx + (py - a.1) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
                        let qx = a.0 + dx * t;
                        let qy = a.1 + dy * t;
                        dmin = dmin.min(((px - qx).powi(2) + (py - qy).powi(2)).sqrt());
                    }
                    if dmin <= thickness {
                        hits += 1;
                    }
                }
            }
            if hits > 0 {
                c.blend(x, y, color, alpha * hits as f32 / 9.0);
            }
        }
    }
    let _ = pad;
}

fn fill_circle_grad(c: &mut Canvas, cx: f32, cy: f32, r: f32, stops: &[(f32, [u8; 3])]) {
    let x0 = (cx - r - 1.0).floor() as i32;
    let x1 = (cx + r + 1.0).ceil() as i32;
    let y0 = (cy - r - 1.0).floor() as i32;
    let y1 = (cy + r + 1.0).ceil() as i32;
    for py in y0..y1 {
        for px in x0..x1 {
            let fx = px as f32 + 0.5;
            let fy = py as f32 + 0.5;
            let sd = sd_circle(fx, fy, cx, cy, r);
            let a = (0.5 - sd).clamp(0.0, 1.0);
            if a <= 0.0 {
                continue;
            }
            let t = (((fx - (cx - r)) / (2.0 * r) + (fy - (cy - r)) / (2.0 * r)) * 0.5).clamp(0.0, 1.0);
            let col = if stops.len() >= 3 {
                if t < 0.5 {
                    mix3(stops[0].1, stops[1].1, t * 2.0)
                } else {
                    mix3(stops[1].1, stops[2].1, (t - 0.5) * 2.0)
                }
            } else if stops.len() == 2 {
                mix3(stops[0].1, stops[1].1, t)
            } else {
                stops.first().map(|s| s.1).unwrap_or(WHITE)
            };
            c.blend(px, py, col, a);
        }
    }
}

// --------------------------- Текст ---------------------------

fn css_scale(font: &FontArc, size_px: f32) -> PxScale {
    let upem = font.units_per_em().unwrap_or(1000.0);
    let ratio = font.height_unscaled() / upem;
    PxScale::from(size_px * ratio)
}

fn text_width(font: &FontArc, text: &str, size_px: f32, tracking_em: f32) -> f32 {
    let scaled = font.as_scaled(css_scale(font, size_px));
    let spacing = size_px * tracking_em;
    let ids: Vec<GlyphId> = text.chars().map(|c| scaled.glyph_id(c)).collect();
    let mut w = 0.0f32;
    for (i, id) in ids.iter().enumerate() {
        w += scaled.h_advance(*id) + spacing;
        if let Some(next) = ids.get(i + 1) {
            w += scaled.kern(*id, *next);
        }
    }
    w
}

#[allow(clippy::too_many_arguments)]
fn draw_text(c: &mut Canvas, font: &FontArc, text: &str, size: f32, tracking: f32, color: [u8; 3], x: f32, baseline: f32, alpha: f32) {
    if alpha <= 0.0 || text.is_empty() {
        return;
    }
    let scale = css_scale(font, size);
    let scaled = font.as_scaled(scale);
    let spacing = size * tracking;
    let ids: Vec<GlyphId> = text.chars().map(|ch| scaled.glyph_id(ch)).collect();
    let mut pen = x;
    for (i, id) in ids.iter().enumerate() {
        let glyph = id.with_scale_and_position(scale, point(pen, baseline));
        if let Some(outline) = scaled.outline_glyph(glyph) {
            let b = outline.px_bounds();
            let ox = b.min.x.round() as i32;
            let oy = b.min.y.round() as i32;
            outline.draw(|gx, gy, cov| {
                c.blend(ox + gx as i32, oy + gy as i32, color, cov * alpha);
            });
        }
        pen += scaled.h_advance(*id) + spacing;
        if let Some(next) = ids.get(i + 1) {
            pen += scaled.kern(*id, *next);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_text_gradient(
    c: &mut Canvas,
    font: &FontArc,
    text: &str,
    size: f32,
    tracking: f32,
    top: [u8; 3],
    bot: [u8; 3],
    x: f32,
    baseline: f32,
    y_top: f32,
    y_bot: f32,
    alpha: f32,
) {
    let scale = css_scale(font, size);
    let scaled = font.as_scaled(scale);
    let spacing = size * tracking;
    let ids: Vec<GlyphId> = text.chars().map(|ch| scaled.glyph_id(ch)).collect();
    let mut pen = x;
    for (i, id) in ids.iter().enumerate() {
        let glyph = id.with_scale_and_position(scale, point(pen, baseline));
        if let Some(outline) = scaled.outline_glyph(glyph) {
            let b = outline.px_bounds();
            let ox = b.min.x.round() as i32;
            let oy = b.min.y.round() as i32;
            outline.draw(|gx, gy, cov| {
                let gy_abs = (oy + gy as i32) as f32;
                let t = ((gy_abs - y_top) / (y_bot - y_top).max(1e-3)).clamp(0.0, 1.0);
                c.blend(ox + gx as i32, oy + gy as i32, mix3(top, bot, t), cov * alpha);
            });
        }
        pen += scaled.h_advance(*id) + spacing;
        if let Some(next) = ids.get(i + 1) {
            pen += scaled.kern(*id, *next);
        }
    }
}

fn ink_bounds(font: &FontArc, text: &str, size: f32, tracking: f32) -> Option<(f32, f32, f32, f32)> {
    let scale = css_scale(font, size);
    let scaled = font.as_scaled(scale);
    let spacing = size * tracking;
    let ids: Vec<GlyphId> = text.chars().map(|ch| scaled.glyph_id(ch)).collect();
    if ids.is_empty() {
        return None;
    }
    let (mut min_x, mut max_x, mut min_y, mut max_y) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
    let mut pen = 0.0f32;
    for (i, id) in ids.iter().enumerate() {
        let glyph = id.with_scale_and_position(scale, point(pen, 0.0));
        if let Some(outline) = scaled.outline_glyph(glyph) {
            let b = outline.px_bounds();
            min_x = min_x.min(b.min.x);
            max_x = max_x.max(b.max.x);
            min_y = min_y.min(b.min.y);
            max_y = max_y.max(b.max.y);
        }
        pen += scaled.h_advance(*id) + spacing;
        if let Some(next) = ids.get(i + 1) {
            pen += scaled.kern(*id, *next);
        }
    }
    if min_x > max_x {
        None
    } else {
        Some((min_x, min_y, max_x, max_y))
    }
}

fn draw_text_ink_centered(c: &mut Canvas, font: &FontArc, text: &str, size: f32, tracking: f32, color: [u8; 3], cx: f32, cy: f32, alpha: f32) {
    if let Some((x0, y0, x1, y1)) = ink_bounds(font, text, size, tracking) {
        let x = cx - (x0 + x1) / 2.0;
        let base = cy - (y0 + y1) / 2.0;
        draw_text(c, font, text, size, tracking, color, x, base, alpha);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_text_ink_centered_grad(c: &mut Canvas, font: &FontArc, text: &str, size: f32, tracking: f32, top: [u8; 3], bot: [u8; 3], cx: f32, cy: f32, alpha: f32) {
    if let Some((x0, y0, x1, y1)) = ink_bounds(font, text, size, tracking) {
        let x = cx - (x0 + x1) / 2.0;
        let base = cy - (y0 + y1) / 2.0;
        draw_text_gradient(c, font, text, size, tracking, top, bot, x, base, cy - (y1 - y0) / 2.0, cy + (y1 - y0) / 2.0, alpha);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_text_centered_x(c: &mut Canvas, font: &FontArc, text: &str, size: f32, tracking: f32, color: [u8; 3], cx: f32, baseline: f32, alpha: f32) {
    let w = text_width(font, text, size, tracking);
    draw_text(c, font, text, size, tracking, color, cx - w / 2.0, baseline, alpha);
}

fn clean_display(s: &str, max_chars: usize) -> String {
    let cleaned: String = s.chars().filter(|c| !c.is_control()).collect();
    let trimmed = cleaned.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    let mut out: String = trimmed.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

fn fit_text(font: &FontArc, text: &str, size: f32, tracking: f32, max_w: f32) -> String {
    let clean = clean_display(text, 48);
    if text_width(font, &clean, size, tracking) <= max_w {
        return clean;
    }
    let chars: Vec<char> = clean.chars().collect();
    let mut out = String::new();
    for ch in chars {
        let mut cand = out.clone();
        cand.push(ch);
        cand.push('…');
        if text_width(font, &cand, size, tracking) > max_w {
            break;
        }
        out.push(ch);
    }
    if out.is_empty() {
        out.push('…');
    } else {
        out.push('…');
    }
    out
}

fn initials_of(nick: &str) -> String {
    let up: Vec<char> = nick.chars().filter(|c| c.is_alphanumeric()).map(|c| c.to_uppercase().next().unwrap_or(c)).collect();
    if up.is_empty() {
        "??".to_string()
    } else if up.len() == 1 {
        format!("{}?", up[0])
    } else {
        format!("{}{}", up[0], up[1])
    }
}

// --------------------------- Иконки FACEIT ---------------------------

fn faceit_png(level: i64) -> &'static [u8] {
    match level {
        1 => include_bytes!("../assets/duel/faceit/1.png"),
        2 => include_bytes!("../assets/duel/faceit/2.png"),
        3 => include_bytes!("../assets/duel/faceit/3.png"),
        4 => include_bytes!("../assets/duel/faceit/4.png"),
        5 => include_bytes!("../assets/duel/faceit/5.png"),
        6 => include_bytes!("../assets/duel/faceit/6.png"),
        7 => include_bytes!("../assets/duel/faceit/7.png"),
        8 => include_bytes!("../assets/duel/faceit/8.png"),
        9 => include_bytes!("../assets/duel/faceit/9.png"),
        10 => include_bytes!("../assets/duel/faceit/10.png"),
        _ => &[],
    }
}

fn faceit_icons() -> &'static [Option<RgbaImage>; 10] {
    static ICONS: OnceLock<[Option<RgbaImage>; 10]> = OnceLock::new();
    ICONS.get_or_init(|| {
        std::array::from_fn(|i| decode_png_rgba(faceit_png(i as i64 + 1)).ok())
    })
}

fn draw_icon_scaled(c: &mut Canvas, img: &RgbaImage, x: f32, y: f32, size: f32, alpha: f32) {
    let n = size.round().max(1.0) as i32;
    let x0 = x.round() as i32;
    let y0 = y.round() as i32;
    let iw = img.w as f32;
    let ih = img.h as f32;
    for dy in 0..n {
        for dx in 0..n {
            let sx = ((dx as f32 + 0.5) / n as f32) * iw - 0.5;
            let sy = ((dy as f32 + 0.5) / n as f32) * ih - 0.5;
            let fx = sx.floor();
            let fy = sy.floor();
            let tx = sx - fx;
            let ty = sy - fy;
            let mut rgba = [0.0f32; 4];
            for (ox, oy, w) in [
                (0i32, 0i32, (1.0 - tx) * (1.0 - ty)),
                (1, 0, tx * (1.0 - ty)),
                (0, 1, (1.0 - tx) * ty),
                (1, 1, tx * ty),
            ] {
                let px = (fx as i32 + ox).clamp(0, img.w as i32 - 1) as usize;
                let py = (fy as i32 + oy).clamp(0, img.h as i32 - 1) as usize;
                let i = (py * img.w + px) * 4;
                for k in 0..4 {
                    rgba[k] += img.px[i + k] as f32 * w;
                }
            }
            let a = rgba[3] / 255.0 * alpha;
            if a > 0.004 {
                c.blend(x0 + dx, y0 + dy, [rgba[0] as u8, rgba[1] as u8, rgba[2] as u8], a);
            }
        }
    }
}

// ============================================================================
// Слои E · Arena Glass
// ============================================================================

fn render_veil() -> Canvas {
    let mut c = Canvas::new(OUT_W, OUT_H);
    for y in 0..OUT_H {
        let fy = y as f32;
        for x in 0..OUT_W {
            let fx = x as f32;
            let ty = fy / OUT_H as f32;
            // линейная вуаль: сверху плотнее, в центре чуть прозрачнее, снизу почти чёрная
            let a_lin = piecewise(&[(0.0, 0.88), (0.30, 0.56), (0.72, 0.62), (1.0, 0.94)], ty);
            let dx = (fx - 960.0) / 960.0;
            let dy = (fy - 540.0) / 540.0;
            let r = (dx * dx + dy * dy).sqrt();
            let vig = ((r - 0.50) / 0.62).clamp(0.0, 1.0).powf(1.7) * 0.38;
            let a = 1.0 - (1.0 - a_lin) * (1.0 - vig);
            // цветные орбы/свечения
            let g_l = radial(fx, fy, 250.0, 500.0, 520.0) * 0.12;
            let g_r = radial(fx, fy, 1670.0, 500.0, 520.0) * 0.15;
            let p_l = radial(fx, fy, 462.0, 500.0, 600.0) * 0.16;
            let p_r = radial(fx, fy, 1458.0, 500.0, 600.0) * 0.19;
            let c_gl = radial(fx, fy, 960.0, 500.0, 240.0) * 0.12;
            let mut col = [4.0f32, 6.0, 10.0];
            let mut add = |rgb: [f32; 3], w: f32| {
                col[0] += rgb[0] * w;
                col[1] += rgb[1] * w;
                col[2] += rgb[2] * w;
            };
            add([201.0, 255.0, 47.0], g_l + p_l);
            add([255.0, 92.0, 92.0], g_r + p_r);
            add([43.0, 231.0, 255.0], c_gl);
            c.blend(
                x as i32,
                y as i32,
                [col[0].clamp(0.0, 255.0) as u8, col[1].clamp(0.0, 255.0) as u8, col[2].clamp(0.0, 255.0) as u8],
                a,
            );
        }
    }
    // мягкие тени под карточками/таймлайном
    c.shadow(CARD_L_X as f32, CARD_Y as f32 + 8.0, CARD_W, CARD_H, 23.0, 22.0, 0.55);
    c.shadow(CARD_R_X as f32, CARD_Y as f32 + 8.0, CARD_W, CARD_H, 23.0, 22.0, 0.55);
    c.shadow(TL_X as f32, TL_Y as f32 + 10.0, TL_W, TL_H, 30.0, 26.0, 0.50);
    c
}

fn piecewise(keys: &[(f32, f32)], t: f32) -> f32 {
    if keys.is_empty() {
        return 0.0;
    }
    if t <= keys[0].0 {
        return keys[0].1;
    }
    for w in keys.windows(2) {
        if t <= w[1].0 {
            let k = (t - w[0].0) / (w[1].0 - w[0].0).max(1e-5);
            return lerp(w[0].1, w[1].1, k);
        }
    }
    keys[keys.len() - 1].1
}

fn radial(fx: f32, fy: f32, cx: f32, cy: f32, r: f32) -> f32 {
    let d = ((fx - cx).powi(2) + (fy - cy).powi(2)).sqrt();
    let t = (1.0 - d / r).clamp(0.0, 1.0);
    t * t
}

fn render_mask() -> Canvas {
    let mut c = Canvas::new(PANEL_W as usize, PANEL_H as usize);
    c.round_rect_solid(0.0, 0.0, PANEL_W, PANEL_H, PANEL_R, WHITE, 1.0);
    c
}

fn render_panel_frame(left: bool) -> Canvas {
    let mut c = Canvas::new(PANEL_W as usize, PANEL_H as usize);
    // рамка-градиент (внутри того же скругления, что и маска)
    let (c0, c1) = if left { (LIME, CYAN) } else { (CORAL, [0xFF, 0x9F, 0x43]) };
    for py in 0..PANEL_H as i32 {
        let fy = py as f32 + 0.5;
        for px in 0..PANEL_W as i32 {
            let fx = px as f32 + 0.5;
            let so = sd_round_rect(fx, fy, 0.0, 0.0, PANEL_W, PANEL_H, PANEL_R);
            if so > 0.5 {
                continue;
            }
            let si = sd_round_rect(fx, fy, 3.2, 3.2, PANEL_W - 6.4, PANEL_H - 6.4, PANEL_R - 3.0);
            let ring = (0.5 - so).clamp(0.0, 1.0) * (0.5 + si).clamp(0.0, 1.0);
            let dy = fy / PANEL_H;
            let dxn = if left { fx / PANEL_W } else { 1.0 - fx / PANEL_W };
            let t = ((dxn + dy) * 0.5).clamp(0.0, 1.0);
            let col = if t < 0.34 {
                mix3(c0, c1, t / 0.34)
            } else {
                mix3(c1, [0xE6, 0xF2, 0xFF], ((t - 0.34) / 0.40).min(1.0) * 0.42)
            };
            if ring > 0.0 {
                c.blend(px, py, col, ring * 0.96);
            }
            // внутренняя верхняя подсветка + мягкое затемнение снизу
            let inside = (0.5 - so).clamp(0.0, 1.0);
            if inside > 0.0 {
                if fy < 6.0 {
                    let a = (1.0 - fy / 6.0).clamp(0.0, 1.0) * 0.20;
                    c.blend(px, py, WHITE, inside * a);
                }
                let bottom_t = ((fy - (PANEL_H - 92.0)) / 92.0).clamp(0.0, 1.0);
                if bottom_t > 0.0 && si > 0.5 {
                    c.blend(px, py, [0, 0, 0], inside * bottom_t * 0.20);
                }
            }
        }
    }
    // лёгкое внешнее свечение по краю (за пределами маски, в пределах канвы)
    let _ = &mut c;
    c
}

fn render_header(c: &mut Canvas, fonts: &Fonts, spec: &DuelSpec) {
    // крылья
    let wing = |cx: &mut Canvas, x0: f32, x1: f32, right_wing: bool| {
        let pts = if right_wing {
            vec![(x0, 38.0), (x1, 34.0), (x1, 74.0), (x0, 70.0)]
        } else {
            vec![(x0, 34.0), (x1, 38.0), (x1, 70.0), (x0, 74.0)]
        };
        fill_polygon(cx, &pts, &|fx, _fy| {
            let t = if right_wing { (x1 - fx) / (x1 - x0) } else { (fx - x0) / (x1 - x0) };
            let t = t.clamp(0.0, 1.0);
            let col = if right_wing { CORAL } else { LIME };
            // прозрачно у внешнего края -> ярко у заголовка
            let a = if t < 0.55 {
                (t / 0.55) * 0.16
            } else {
                0.16 + ((t - 0.55) / 0.45) * 0.66
            };
            (col, a)
        });
        if right_wing {
            cx.round_rect_solid(x1 - 4.0, 34.0, 5.0, 40.0, 0.0, CORAL, 0.95);
        } else {
            cx.round_rect_solid(x0 - 1.0, 34.0, 5.0, 40.0, 0.0, LIME, 0.95);
        }
    };
    wing(c, 316.0, 540.0, false);
    wing(c, 1380.0, 1604.0, true);

    // заголовок
    let title = "HAYLAYTCS ARENA";
    let tw = text_width(&fonts.display, title, 42.0, 0.02);
    let tx = 960.0 - tw / 2.0;
    draw_text(c, &fonts.display, title, 42.0, 0.02, [0, 0, 0], tx, 55.0, 0.55);
    draw_text(c, &fonts.display, title, 42.0, 0.02, [0x5A, 0xE8, 0xFF], tx, 52.5, 0.18);
    draw_text(c, &fonts.display, title, 42.0, 0.02, INK, tx, 52.0, 1.0);

    // подпись-пилюля
    let runs: Vec<(String, [u8; 3])> = vec![
        ("2 POV".into(), [0xD6, 0xE0, 0xEB]),
        (" · ".into(), LIME),
        (spec.map_upper(), WHITE),
        (" · ".into(), LIME),
        (format!("ROUND {}", spec.round), [0xD6, 0xE0, 0xEB]),
        (" · ".into(), LIME),
        (spec.tag(), WHITE),
    ];
    let size = 13.0f32;
    let tracking = 0.12f32;
    let total: f32 = runs.iter().map(|(s, _)| text_width(&fonts.mono, s, size, tracking)).sum();
    let pw = total + 54.0;
    let ph = 30.0;
    let px0 = 960.0 - pw / 2.0;
    let py0 = 64.0;
    let hex_pts = vec![
        (px0 + 15.0, py0),
        (px0 + pw - 15.0, py0),
        (px0 + pw, py0 + ph / 2.0),
        (px0 + pw - 15.0, py0 + ph),
        (px0 + 15.0, py0 + ph),
        (px0, py0 + ph / 2.0),
    ];
    fill_polygon(c, &hex_pts, &|_fx, fy| {
        let k = ((fy - py0) / ph).clamp(0.0, 1.0);
        (mix3([20, 29, 40], [9, 13, 19], k), 0.97)
    });
    stroke_polygon(c, &hex_pts, 1.0, [255, 255, 255], 0.16);
    let mut x = 960.0 - total / 2.0;
    for (txt, col) in &runs {
        draw_text(c, &fonts.mono, txt, size, tracking, *col, x, py0 + 19.8, 0.96);
        x += text_width(&fonts.mono, txt, size, tracking);
    }
}

#[derive(Clone, Copy, PartialEq)]
enum PillTone {
    Neutral,
    Alive,
    Dead,
}

struct CardData<'a> {
    nick: &'a str,
    level: Option<i64>,
    elo: Option<f64>,
    pill: &'a str,
    tone: PillTone,
    left: bool,
}

fn render_card(c: &mut Canvas, fonts: &Fonts, x: f32, y: f32, d: &CardData) {
    let w = CARD_W;
    let h = CARD_H;
    let r = 23.0;
    let accent = if d.left { LIME } else { CORAL };
    // фон карточки
    c.round_rect_v(x, y, w, h, r, [34, 44, 59], 0.88, [13, 18, 26], 0.90);
    // рамка + акцент снизу
    for py in (y - 1.0).floor() as i32..(y + h + 1.0).ceil() as i32 {
        let fy = py as f32 + 0.5;
        for px in (x - 1.0).floor() as i32..(x + w + 1.0).ceil() as i32 {
            let fx = px as f32 + 0.5;
            let so = sd_round_rect(fx, fy, x, y, w, h, r);
            if so > 0.5 {
                continue;
            }
            let si = sd_round_rect(fx, fy, x + 1.2, y + 1.2, w - 2.4, h - 2.4, r - 1.2);
            let ring = (0.5 - so).clamp(0.0, 1.0) * (0.5 + si).clamp(0.0, 1.0);
            if ring > 0.0 {
                if fy > y + h - 4.5 {
                    c.blend(px, py, accent, ring * 0.70);
                } else {
                    c.blend(px, py, WHITE, ring * 0.20);
                }
            }
        }
    }
    // аватар
    let ava_cx = if d.left { x + 45.0 } else { x + w - 45.0 };
    let ava_cy = y + 50.0;
    let ava_r = 30.0;
    let grad: &[(f32, [u8; 3])] = if d.left {
        &[(0.0, [0xDF, 0xFF, 0x7A]), (0.55, [0x5F, 0xE0, 0x8F]), (1.0, [0x22, 0xB8, 0xC9])]
    } else {
        &[(0.0, [0xFF, 0xC0, 0x7A]), (0.58, [0xFF, 0x6B, 0x6B]), (1.0, [0xE8, 0x34, 0x4E])]
    };
    fill_circle_grad(c, ava_cx, ava_cy, ava_r, grad);
    // кольцо аватара
    for py in (ava_cy - ava_r - 4.0) as i32..(ava_cy + ava_r + 4.0) as i32 {
        for px in (ava_cx - ava_r - 4.0) as i32..(ava_cx + ava_r + 4.0) as i32 {
            let so = sd_circle(px as f32 + 0.5, py as f32 + 0.5, ava_cx, ava_cy, ava_r + 2.2);
            let si = sd_circle(px as f32 + 0.5, py as f32 + 0.5, ava_cx, ava_cy, ava_r + 0.2);
            let ring = (0.5 - so).clamp(0.0, 1.0) * (0.5 + si).clamp(0.0, 1.0);
            if ring > 0.0 {
                c.blend(px, py, accent, ring * 0.74);
            }
        }
    }
    draw_text_ink_centered(c, &fonts.display, &initials_of(d.nick), 18.0, -0.01, if d.left { [7, 10, 15] } else { [34, 9, 12] }, ava_cx, ava_cy - 0.5, 1.0);

    let text_left = x + 87.0;
    let text_right = x + w - 87.0;
    let max_text = text_right - text_left;
    let nick = fit_text(&fonts.display, d.nick, 22.0, -0.01, max_text);
    let nw = text_width(&fonts.display, &nick, 22.0, -0.01);
    let nx = if d.left { text_left } else { text_right - nw };
    draw_text(c, &fonts.display, &nick, 22.0, -0.01, INK, nx, y + 43.5, 1.0);

    // мета-строка: [иконка][LVL][ELO][плашка]
    let meta_cy = y + 65.0;
    let lvl_txt = d.level.map(|l| format!("LVL {}", l.clamp(1, 10)));
    let lvl_w = lvl_txt.as_ref().map(|t| text_width(&fonts.bold, t, 11.5, 0.01) + 13.0).unwrap_or(0.0);
    let elo_txt = d.elo.map(|e| format!("{:.0} ELO", e)).unwrap_or_else(|| "ELO —".to_string());
    let elo_w = text_width(&fonts.mono, &elo_txt, 10.0, 0.03);
    let pill_txt = fit_text(&fonts.display, d.pill, 8.8, 0.02, 154.0);
    let pill_w = text_width(&fonts.display, &pill_txt, 8.8, 0.02) + 12.0;
    let icon_sz = 25.0f32;
    let has_icon = d.level.is_some();
    let mut total = 0.0;
    if has_icon {
        total += icon_sz + 6.0;
    }
    if lvl_w > 0.0 {
        total += lvl_w + 6.0;
    }
    total += elo_w + 6.0 + pill_w;
    let mut cx = if d.left { text_left } else { text_right - total };
    if let Some(lv) = d.level {
        if let Some(Some(img)) = faceit_icons().get((lv.clamp(1, 10) - 1) as usize) {
            draw_icon_scaled(c, img, cx, meta_cy - icon_sz / 2.0, icon_sz, 1.0);
        }
        cx += icon_sz + 6.0;
        let pill_h = 21.0;
        let bg = if d.left { LIME } else { [0xE8, 0x3B, 0x4A] };
        c.round_rect_solid(cx, meta_cy - pill_h / 2.0, lvl_w, pill_h, 6.0, bg, 0.96);
        if let Some(t) = &lvl_txt {
            let tw = text_width(&fonts.bold, t, 11.5, 0.01);
            draw_text(c, &fonts.bold, t, 11.5, 0.01, if d.left { [10, 12, 16] } else { WHITE }, cx + (lvl_w - tw) / 2.0, meta_cy + 4.1, 1.0);
        }
        cx += lvl_w + 6.0;
    }
    draw_text(c, &fonts.mono, &elo_txt, 10.0, 0.03, MUT, cx, meta_cy + 3.6, 0.98);
    cx += elo_w + 6.0;
    let pill_h = 21.0;
    let (bg, bg_a, border, border_a, fg) = match d.tone {
        PillTone::Neutral => ([255u8, 255u8, 255u8], 0.08, [255u8, 255u8, 255u8], 0.16, [0xE7, 0xEE, 0xF6]),
        PillTone::Alive => ([43, 231, 255], 0.10, CYAN, 0.40, [0x9D, 0xF0, 0xFF]),
        PillTone::Dead => (CORAL, 0.12, CORAL, 0.48, [0xFF, 0xB3, 0xAA]),
    };
    c.round_rect_solid(cx, meta_cy - pill_h / 2.0, pill_w, pill_h, 6.0, bg, bg_a);
    // тонкая рамка плашки
    for py in (meta_cy - pill_h / 2.0 - 1.0) as i32..(meta_cy + pill_h / 2.0 + 1.0) as i32 {
        for px in (cx - 1.0) as i32..(cx + pill_w + 1.0) as i32 {
            let fx = px as f32 + 0.5;
            let fy = py as f32 + 0.5;
            let so = sd_round_rect(fx, fy, cx, meta_cy - pill_h / 2.0, pill_w, pill_h, 6.0);
            let si = sd_round_rect(fx, fy, cx + 1.0, meta_cy - pill_h / 2.0 + 1.0, pill_w - 2.0, pill_h - 2.0, 5.0);
            let ring = (0.5 - so).clamp(0.0, 1.0) * (0.5 + si).clamp(0.0, 1.0);
            if ring > 0.0 {
                c.blend(px, py, border, ring * border_a);
            }
        }
    }
    if !pill_txt.is_empty() {
        let tw = text_width(&fonts.display, &pill_txt, 8.8, 0.02);
        draw_text(c, &fonts.display, &pill_txt, 8.8, 0.02, fg, cx + (pill_w - tw) / 2.0, meta_cy + 3.2, 1.0);
    }
}

fn render_column(c: &mut Canvas, fonts: &Fonts, spec: &DuelSpec) {
    let x = COL_X;
    let y = COL_Y;
    let w = COL_W;
    let h = COL_H;
    let cx = x + w / 2.0;
    // внешний градиентный шестиугольник
    let outer = vec![
        (cx, y),
        (x + w, y + 22.0),
        (x + w, y + h - 22.0),
        (cx, y + h),
        (x, y + h - 22.0),
        (x, y + 22.0),
    ];
    let grad_stops = [
        (0.0, CYAN),
        (0.26, LIME),
        (0.50, AMBER),
        (0.74, CORAL),
        (1.0, PINK),
    ];
    let stops_full: Vec<(f32, [u8; 3], f32)> = grad_stops.iter().map(|(t, c)| (*t, *c, 1.0)).collect();
    fill_polygon(c, &outer, &|_fx, fy| sample_stops(&stops_full, ((fy - y) / h).clamp(0.0, 1.0)));
    // внутренний тёмный шестиугольник
    let inner = vec![
        (cx, y + 4.2),
        (x + w - 4.2, y + 25.0),
        (x + w - 4.2, y + h - 25.0),
        (cx, y + h - 4.2),
        (x + 4.2, y + h - 25.0),
        (x + 4.2, y + 25.0),
    ];
    fill_polygon(c, &inner, &|_fx, fy| {
        let t = ((fy - y) / h).clamp(0.0, 1.0);
        (mix3([24, 34, 49], [6, 9, 14], t), 1.0)
    });

    // ROUND 30
    let r1 = "ROUND ";
    let r2 = format!("{}", spec.round);
    let w1 = text_width(&fonts.mono, r1, 9.5, 0.17);
    let w2 = text_width(&fonts.mono, &r2, 9.5, 0.17);
    let rx = cx - (w1 + w2) / 2.0;
    draw_text(c, &fonts.mono, r1, 9.5, 0.17, [0x9E, 0xB0, 0xC2], rx, y + 34.0, 0.95);
    draw_text(c, &fonts.mono, &r2, 9.5, 0.17, WHITE, rx + w1, y + 34.0, 1.0);

    // VS
    draw_text_ink_centered(c, &fonts.display, "VS", 54.0, -0.03, [0, 0, 0], cx, y + 84.0, 0.5);
    draw_text_ink_centered_grad(c, &fonts.display, "VS", 54.0, -0.03, [0x7D, 0xF2, 0xFF], [0xFF, 0x5C, 0x5C], cx, y + 82.0, 1.0);

    // DE_MIRAGE
    draw_text_centered_x(c, &fonts.mono, &spec.map_upper(), 9.0, 0.16, [0x9F, 0xB0, 0xC2], cx, y + 124.0, 0.95);

    // 4K / тег
    let tag = spec.tag();
    let mut tag_size = 11.5f32;
    while tag_size > 7.5 && text_width(&fonts.display, &tag, tag_size, 0.06) > 92.0 {
        tag_size -= 0.5;
    }
    let tag_w = text_width(&fonts.display, &tag, tag_size, 0.06) + 22.0;
    let tag_h = 22.0;
    let ty0 = y + 190.0;
    let tx0 = cx - tag_w / 2.0;
    let chip = vec![
        (tx0, ty0),
        (tx0 + tag_w, ty0),
        (tx0 + tag_w, ty0 + tag_h - 5.0),
        (tx0 + tag_w - 5.0, ty0 + tag_h),
        (tx0, ty0 + tag_h),
    ];
    fill_polygon(c, &chip, &|_fx, _fy| (LIME, 1.0));
    draw_text_ink_centered(c, &fonts.display, &tag, tag_size, 0.06, [7, 10, 15], cx, ty0 + tag_h / 2.0 - 0.3, 1.0);

    // нижние подписи
    draw_text_centered_x(c, &fonts.mono, &spec.column_line1(), 8.0, 0.10, [0x7E, 0x91, 0xA6], cx, y + 234.0, 0.98);
    draw_text_centered_x(c, &fonts.mono, "2 POV · 1080P60", 8.0, 0.10, [0x7E, 0x91, 0xA6], cx, y + 247.0, 0.98);
}

fn render_timeline_base(c: &mut Canvas, fonts: &Fonts, spec: &DuelSpec) {
    let x = TL_X as f32;
    let y = TL_Y as f32;
    let w = TL_W;
    let h = TL_H;
    c.round_rect_grad_stops(
        x,
        y,
        w,
        h,
        30.0,
        &[(0.0, [29, 38, 52], 0.88), (1.0, [10, 14, 20], 0.93)],
    );
    // рамка + блик сверху
    for py in (y - 1.0).floor() as i32..(y + h + 1.0).ceil() as i32 {
        let fy = py as f32 + 0.5;
        for px in (x - 1.0).floor() as i32..(x + w + 1.0).ceil() as i32 {
            let fx = px as f32 + 0.5;
            let so = sd_round_rect(fx, fy, x, y, w, h, 30.0);
            let si = sd_round_rect(fx, fy, x + 1.4, y + 1.4, w - 2.8, h - 2.8, 28.6);
            let ring = (0.5 - so).clamp(0.0, 1.0) * (0.5 + si).clamp(0.0, 1.0);
            if ring > 0.0 {
                c.blend(px, py, WHITE, ring * 0.18);
            }
            let inside = (0.5 - so).clamp(0.0, 1.0);
            if inside > 0.0 && fy < y + 5.0 {
                c.blend(px, py, WHITE, inside * (1.0 - (fy - y) / 5.0).clamp(0.0, 1.0) * 0.16);
            }
        }
    }
    // шапка таймлайна
    draw_text(c, &fonts.mono, "ХРОНОЛОГИЯ РАЗМЕНА", 9.5, 0.16, [0x8B, 0x9A, 0xAB], x + 50.0, y + 27.0, 0.95);
    let count = spec.timeline_count_label();
    let cw = text_width(&fonts.mono, &count, 9.5, 0.16);
    draw_text(c, &fonts.mono, &count, 9.5, 0.16, [0x8B, 0x9A, 0xAB], x + w - 50.0 - cw, y + 27.0, 0.95);
    let pill = spec.timeline_pill();
    let ps = 10.0f32;
    let ptrack = 0.02f32;
    let pw = text_width(&fonts.display, &pill, ps, ptrack) + 20.0;
    let ph = 22.0;
    let px0 = x + w / 2.0 - pw / 2.0;
    let py0 = y + 14.0;
    c.round_rect_solid(px0, py0, pw, ph, 7.0, LIME, 1.0);
    draw_text_ink_centered(c, &fonts.display, &pill, ps, ptrack, [7, 10, 15], x + w / 2.0, py0 + ph / 2.0 - 0.3, 1.0);
}

fn render_pips(fonts_placeholder: bool, n: usize, count: usize) -> Canvas {
    let _ = fonts_placeholder;
    let mut c = Canvas::new(PIPS_W, PIPS_H);
    let n = n.clamp(1, 5);
    let (size, gap) = if n <= 4 { (14.4f32, 19.0f32) } else { (11.6f32, 14.5f32) };
    let total = size + gap * (n - 1) as f32;
    let start = PIPS_W as f32 / 2.0 - total / 2.0;
    let cy = PIPS_H as f32 / 2.0;
    for i in 0..n {
        let cx = start + size * 0.5 + i as f32 * gap;
        let state = if i < count {
            if i + 1 == count { 2 } else { 1 } // active / done
        } else if i == count {
            3 // next
        } else {
            0 // future
        };
        let r = size * 0.5;
        let diamond = |rad: f32| -> Vec<(f32, f32)> {
            vec![(cx, cy - rad), (cx + rad, cy), (cx, cy + rad), (cx - rad, cy)]
        };
        // свечение/ореол
        match state {
            1 => fill_polygon(&mut c, &diamond(r + 5.0), &|_x, _y| (LIME, 0.20)),
            2 => fill_polygon(&mut c, &diamond(r + 5.0), &|_x, _y| (CORAL, 0.22)),
            3 => fill_polygon(&mut c, &diamond(r + 4.5), &|_x, _y| (LIME, 0.10)),
            _ => {}
        }
        let fill = match state {
            1 => LIME,
            2 => CORAL,
            _ => [0x18, 0x22, 0x2F],
        };
        fill_polygon(&mut c, &diamond(r), &|_x, _y| (fill, if state == 0 { 0.75 } else { 1.0 }));
        if state == 0 {
            stroke_polygon(&mut c, &diamond(r), 1.5, WHITE, 0.24);
        } else if state == 3 {
            stroke_polygon(&mut c, &diamond(r), 1.8, LIME, 0.78);
        }
    }
    c
}

fn state_schedule(times: &[f64], duration: f64) -> Vec<(usize, f64, Option<f64>)> {
    // times уже отсортированы; состояние c = сколько убийств уже произошло
    let mut uniq: Vec<f64> = Vec::new();
    for t in times {
        let t = t.clamp(0.0, duration.max(0.0));
        if uniq.last().map(|x| (t - *x).abs() > 0.02).unwrap_or(true) {
            uniq.push(t);
        }
    }
    let n = uniq.len();
    let mut out = Vec::new();
    for c in 0..=n {
        let from = if c == 0 { 0.0 } else { uniq[c - 1] };
        let to = if c < n { Some(uniq[c]) } else { None };
        if let Some(t) = to {
            if t <= from + 0.02 {
                continue;
            }
        }
        out.push((c, from, to));
    }
    out
}

fn render_timeline_state(fonts: &Fonts, spec: &DuelSpec, count: usize) -> Canvas {
    let mut c = Canvas::new(TL_W as usize, TL_BODY_H);
    let n = spec.timeline.len().max(1);
    // линия таймлайна
    let lx0 = 50.0f32;
    let lx1 = TL_W - 50.0;
    let ly = 22.0f32;
    for x in (lx0 as i32)..(lx1 as i32) {
        let fx = x as f32 + 0.5;
        let t = (fx - lx0) / (lx1 - lx0);
        let (col, a) = if t < 0.5 {
            let k = t * 2.0;
            (mix3(LIME, [255, 255, 255], k), lerp(0.42, 0.13, k))
        } else {
            let k = (t - 0.5) * 2.0;
            (mix3([255, 255, 255], CORAL, k), lerp(0.13, 0.42, k))
        };
        for dy in 0..2 {
            c.blend(x, ly.round() as i32 - 1 + dy, col, a);
        }
    }
    let avail = (TL_W - 100.0) as f32;
    for i in 0..n {
        let cx = lx0 + avail * (i as f32 + 0.5) / n as f32;
        let k = &spec.timeline[i.min(spec.timeline.len().saturating_sub(1))];
        let state = if i < count {
            if i + 1 == count { 2 } else { 1 }
        } else if i == count {
            3
        } else {
            0
        };
        // кружок: ореол, кольцо, точка (цвета как в демо E)
        match state {
            1 => {
                fill_circle_alpha(&mut c, cx, ly, 18.0, LIME, 0.16);
                fill_circle_border(&mut c, cx, ly, 13.0, 1.6, LIME, 1.0);
                fill_circle_alpha(&mut c, cx, ly, 3.8, LIME, 1.0);
            }
            2 => {
                fill_circle_alpha(&mut c, cx, ly, 18.5, CORAL, 0.20);
                fill_circle_border(&mut c, cx, ly, 13.0, 1.8, CORAL, 1.0);
                fill_circle_alpha(&mut c, cx, ly, 3.8, CORAL, 1.0);
            }
            3 => {
                fill_circle_alpha(&mut c, cx, ly, 18.0, LIME, 0.10);
                fill_circle_border(&mut c, cx, ly, 13.0, 1.6, LIME, 0.75);
                fill_circle_alpha(&mut c, cx, ly, 3.8, [0x43, 0x50, 0x65], 1.0);
            }
            _ => {
                fill_circle_alpha(&mut c, cx, ly, 12.5, [12, 17, 24], 0.96);
                fill_circle_border(&mut c, cx, ly, 13.0, 1.4, WHITE, 0.24);
                fill_circle_alpha(&mut c, cx, ly, 3.8, [0x43, 0x50, 0x65], 1.0);
            }
        }
        let alpha = if state == 0 { 0.42 } else { 1.0 };
        let slot_w = avail / n as f32;
        let name = fit_text(&fonts.bold, &k.victim, 13.0, 0.0, (slot_w - 12.0).max(40.0));
        let name_col = if state >= 1 { [0xF2, 0xF7, 0xFC] } else { [0xAE, 0xBB, 0xC9] };
        draw_text_centered_x(&mut c, &fonts.bold, &name, 13.0, 0.0, name_col, cx, 56.0, alpha);
        let pseudo = k.tag == "СМЕРТЬ" || k.victim == "ДЕФЬЮЗ";
        if !pseudo {
            let em = if k.tag.is_empty() { format!("{}", i + 1) } else { format!("{} · {}", k.tag, i + 1) };
            let em_col = match state {
                1 => LIME,
                2 => [0xFF, 0x8A, 0x80],
                _ => [0x6F, 0x80, 0x93],
            };
            draw_text_centered_x(&mut c, &fonts.mono, &em, 8.5, 0.12, em_col, cx, 74.0, if state == 0 { 0.6 } else { 1.0 });
        }
    }
    c
}

fn fill_circle_alpha(c: &mut Canvas, cx: f32, cy: f32, r: f32, color: [u8; 3], alpha: f32) {
    let x0 = (cx - r - 1.0).floor() as i32;
    let x1 = (cx + r + 1.0).ceil() as i32;
    let y0 = (cy - r - 1.0).floor() as i32;
    let y1 = (cy + r + 1.0).ceil() as i32;
    for py in y0..y1 {
        for px in x0..x1 {
            let sd = sd_circle(px as f32 + 0.5, py as f32 + 0.5, cx, cy, r);
            let a = (0.5 - sd).clamp(0.0, 1.0);
            if a > 0.0 {
                c.blend(px, py, color, a * alpha);
            }
        }
    }
}

fn fill_circle_border(c: &mut Canvas, cx: f32, cy: f32, r: f32, th: f32, color: [u8; 3], alpha: f32) {
    let x0 = (cx - r - 2.0).floor() as i32;
    let x1 = (cx + r + 2.0).ceil() as i32;
    let y0 = (cy - r - 2.0).floor() as i32;
    let y1 = (cy + r + 2.0).ceil() as i32;
    for py in y0..y1 {
        for px in x0..x1 {
            let fx = px as f32 + 0.5;
            let fy = py as f32 + 0.5;
            let so = sd_circle(fx, fy, cx, cy, r);
            let si = sd_circle(fx, fy, cx, cy, r - th);
            let ring = (0.5 - so).clamp(0.0, 1.0) * (0.5 + si).clamp(0.0, 1.0);
            if ring > 0.0 {
                c.blend(px, py, color, ring * alpha);
            }
        }
    }
}

fn render_killed(fonts: &Fonts, spec: &DuelSpec) -> Canvas {
    let mut c = Canvas::new(PANEL_W as usize, PANEL_H as usize);
    // затемнение внутри скруглённой панели
    for py in 0..PANEL_H as i32 {
        for px in 0..PANEL_W as i32 {
            let fx = px as f32 + 0.5;
            let fy = py as f32 + 0.5;
            let sd = sd_round_rect(fx, fy, 0.0, 0.0, PANEL_W, PANEL_H, PANEL_R);
            let inside = (0.5 - sd).clamp(0.0, 1.0);
            if inside <= 0.0 {
                continue;
            }
            let red = radial(fx, fy, PANEL_W / 2.0, PANEL_H / 2.0, 430.0) * 0.18;
            c.blend(px, py, [5, 8, 12], inside * 0.62);
            if red > 0.0 {
                c.blend(px, py, [150, 26, 38], inside * red);
            }
        }
    }
    // карточка «УБИТ»
    let cw = 448.0f32;
    let ch = 212.0f32;
    let cx = PANEL_W / 2.0;
    let cy = PANEL_H / 2.0;
    let x = cx - cw / 2.0;
    let y = cy - ch / 2.0;
    c.shadow(x, y + 8.0, cw, ch, 24.0, 28.0, 0.55);
    c.round_rect_grad_stops(x, y, cw, ch, 24.0, &[(0.0, [42, 22, 27], 0.92), (1.0, [13, 10, 14], 0.95)]);
    for py in (y - 1.5).floor() as i32..(y + ch + 1.5).ceil() as i32 {
        for px in (x - 1.5).floor() as i32..(x + cw + 1.5).ceil() as i32 {
            let fx = px as f32 + 0.5;
            let fy = py as f32 + 0.5;
            let so = sd_round_rect(fx, fy, x, y, cw, ch, 24.0);
            let si = sd_round_rect(fx, fy, x + 1.4, y + 1.4, cw - 2.8, ch - 2.8, 23.0);
            let ring = (0.5 - so).clamp(0.0, 1.0) * (0.5 + si).clamp(0.0, 1.0);
            if ring > 0.0 {
                c.blend(px, py, CORAL, ring * 0.50);
            }
            let inside = (0.5 - so).clamp(0.0, 1.0);
            if inside > 0.0 && fy < y + 5.0 {
                c.blend(px, py, WHITE, inside * (1.0 - (fy - y) / 5.0).clamp(0.0, 1.0) * 0.14);
            }
        }
    }
    let sub = spec.right.last().map(|s| s.sub.clone()).unwrap_or_else(|| "жертва кила".to_string());
    let head = format!("POV ПРОТИВНИКА · {}", clean_display(&sub, 40));
    let hw = text_width(&fonts.mono, &head, 10.5, 0.14);
    let total = 8.0 + 8.0 + hw;
    let hx = cx - total / 2.0;
    fill_circle_alpha(&mut c, hx + 4.0, y + 38.0, 3.4, CORAL, 1.0);
    draw_text(&mut c, &fonts.mono, &head, 10.5, 0.14, [0xFF, 0x9A, 0x90], hx + 16.0, y + 42.0, 0.98);
    // УБИТ
    draw_text_ink_centered(&mut c, &fonts.display, "УБИТ", 84.0, 0.01, [0, 0, 0], cx, y + 111.0, 0.45);
    draw_text_ink_centered(&mut c, &fonts.display, "УБИТ", 84.0, 0.01, [0xFF, 0x6A, 0x6A], cx, y + 108.0, 1.0);
    draw_text_centered_x(&mut c, &fonts.bold, "POV противника завершён", 18.0, 0.0, [0xF3, 0xF7, 0xFB], cx, y + 171.0, 1.0);
    // градиентная линия
    for i in 0..74 {
        let t = i as f32 / 73.0;
        let a = (1.0 - (2.0 * t - 1.0).abs()).clamp(0.0, 1.0) * 0.8;
        c.blend((cx - 37.0 + i as f32) as i32, (y + 188.0) as i32, CORAL, a);
        c.blend((cx - 37.0 + i as f32) as i32, (y + 189.0) as i32, CORAL, a * 0.6);
    }
    c
}

fn render_top_base(fonts: &Fonts, spec: &DuelSpec) -> Canvas {
    let mut c = Canvas::new(OUT_W, OUT_H);
    render_header(&mut c, fonts, spec);
    // левая карточка
    let left = CardData {
        nick: &spec.player,
        level: spec.player_level,
        elo: spec.player_elo,
        pill: &format!("POV 1 · {}", spec.tag()),
        tone: PillTone::Neutral,
        left: true,
    };
    render_card(&mut c, fonts, CARD_L_X as f32, CARD_Y as f32, &left);
    render_column(&mut c, fonts, spec);
    render_timeline_base(&mut c, fonts, spec);
    c
}

fn render_right_card(fonts: &Fonts, side: &DuelSide, spec: &DuelSpec, dead: bool) -> Canvas {
    let mut c = Canvas::new(CARD_W as usize, CARD_H as usize);
    let d = CardData {
        nick: &side.name,
        level: side.level,
        elo: side.elo,
        pill: if dead { "УБИТ" } else { "В ИГРЕ" },
        tone: if dead { PillTone::Dead } else { PillTone::Alive },
        left: false,
    };
    render_card(&mut c, fonts, 0.0, 0.0, &d);
    let _ = spec;
    c
}

// ============================================================================
// Сборка видео через ffmpeg
// ============================================================================

struct DynOverlay {
    path: PathBuf,
    x: i32,
    y: i32,
    from: f64,
    to: Option<f64>,
}

fn enable_expr(from: f64, to: Option<f64>) -> Option<String> {
    let a = from.max(0.0);
    match to {
        Some(t) if a <= 0.001 && t >= 99999.0 => None,
        Some(t) if a <= 0.001 => Some(format!("lt(t,{:.3})", t)),
        Some(t) => Some(format!("gte(t,{:.3})*lt(t,{:.3})", a, t)),
        None if a <= 0.001 => None,
        None => Some(format!("gte(t,{:.3})", a)),
    }
}

fn uuid_like() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let n = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    format!("{:x}{:x}", std::process::id(), n)
}

/// Отрисовать 2 POV дуэль в стиле E · Arena Glass. Возвращает длительность результата (если удалось).
pub fn render_duel(main_file: &Path, opp_file: &Path, out_file: &Path, quality: &str, spec: &DuelSpec) -> Result<Option<f64>, String> {
    let ffmpeg = crate::paths::ffmpeg_exe();
    let Some(parent) = out_file.parent() else { return Err("нет папки для дуэли".into()) };
    let tmp = parent.join(format!("_duel_{}", uuid_like()));
    std::fs::create_dir_all(&tmp).map_err(|e| format!("Не создать {}: {}", tmp.display(), e))?;
    let run = (|| -> Result<Option<f64>, String> {
        let fonts = Fonts::load()?;
        let dur = if spec.duration.is_finite() && spec.duration > 0.1 { spec.duration } else { 60.0 };

        // --- статические слои ---
        let mask_p = tmp.join("mask.png");
        render_mask().save(&mask_p)?;
        let veil_p = tmp.join("veil.png");
        render_veil().save(&veil_p)?;
        let frame_l_p = tmp.join("frame_l.png");
        render_panel_frame(true).save(&frame_l_p)?;
        let frame_r_p = tmp.join("frame_r.png");
        render_panel_frame(false).save(&frame_r_p)?;
        let base_p = tmp.join("base.png");
        render_top_base(&fonts, spec).save(&base_p)?;

        // --- динамические слои ---
        let mut dyns: Vec<DynOverlay> = Vec::new();

        // карточки правого игрока: интервалы по DuelSide.until, последняя — жива/УБИТ по last_death
        let sides: Vec<DuelSide> = if spec.right.is_empty() {
            vec![DuelSide { name: "Противник".into(), sub: "жертва кила".into(), until: None, level: None, elo: None }]
        } else {
            spec.right.clone()
        };
        let total_sides = sides.len();
        let mut cursor = 0.0f64;
        let mut card_idx = 0usize;
        let finish = spec.finish_last();
        for (i, side) in sides.iter().enumerate() {
            let start = cursor;
            let end = side.until.unwrap_or(dur);
            let is_last = i + 1 == total_sides;
            if is_last {
                if let Some(d) = finish {
                    let d_clamped = d.clamp(start + 0.02, end.max(start + 0.04));
                    if d_clamped > start + 0.04 && d_clamped < end - 0.04 {
                        let p1 = tmp.join(format!("rcard_{}_a.png", card_idx));
                        render_right_card(&fonts, side, spec, false).save(&p1)?;
                        dyns.push(DynOverlay { path: p1, x: CARD_R_X, y: CARD_Y, from: start, to: Some(d_clamped) });
                        card_idx += 1;
                        let p2 = tmp.join(format!("rcard_{}_b.png", card_idx));
                        render_right_card(&fonts, side, spec, true).save(&p2)?;
                        dyns.push(DynOverlay { path: p2, x: CARD_R_X, y: CARD_Y, from: d_clamped, to: if end < dur - 0.01 { Some(end) } else { None } });
                        card_idx += 1;
                        cursor = end;
                        continue;
                    }
                }
                let p = tmp.join(format!("rcard_{}.png", card_idx));
                render_right_card(&fonts, side, spec, finish.map(|d| d <= start + 0.04).unwrap_or(false)).save(&p)?;
                dyns.push(DynOverlay { path: p, x: CARD_R_X, y: CARD_Y, from: start, to: if end < dur - 0.01 { Some(end) } else { None } });
                card_idx += 1;
            } else {
                let p = tmp.join(format!("rcard_{}.png", card_idx));
                render_right_card(&fonts, side, spec, false).save(&p)?;
                dyns.push(DynOverlay { path: p, x: CARD_R_X, y: CARD_Y, from: start, to: Some(end) });
                card_idx += 1;
            }
            cursor = end;
        }

        // таймлайн и ромбы в колонке: состояния по мере убийств
        let times: Vec<f64> = spec.timeline.iter().map(|k| (k.time - 0.04).max(0.0)).collect();
        let schedule = state_schedule(&times, dur);
        let n_kills = spec.timeline.len().clamp(1, 5);
        for (count, from, to) in &schedule {
            let p = tmp.join(format!("pips_{}.png", count));
            render_pips(false, n_kills, *count).save(&p)?;
            dyns.push(DynOverlay { path: p, x: PIPS_X, y: PIPS_Y, from: *from, to: *to });
            let p = tmp.join(format!("tl_{}.png", count));
            render_timeline_state(&fonts, spec, *count).save(&p)?;
            dyns.push(DynOverlay { path: p, x: TL_X, y: TL_BODY_Y, from: *from, to: *to });
        }

        // плашка «УБИТ» поверх правого POV после смерти последней жертвы
        let mut killed_k: Option<usize> = None;
        if let Some(d) = finish {
            if d < dur - 0.02 {
                let p = tmp.join("killed.png");
                render_killed(&fonts, spec).save(&p)?;
                killed_k = Some(dyns.len());
                dyns.push(DynOverlay { path: p, x: PANEL_R_X, y: PANEL_Y, from: d, to: None });
            }
        }

        // --- ffmpeg filter_complex ---
        let mut parts: Vec<String> = vec![
            "[2:v]split=2[mk1][mk2]".into(),
            "[0:v]split=2[bgsrc][lsrc]".into(),
            "[bgsrc]scale=1920:1080:force_original_aspect_ratio=increase,crop=1920:1080,boxblur=28:2,eq=brightness=-0.08:saturation=1.12[bgraw]".into(),
            "[bgraw][3:v]overlay=0:0:format=auto[bg1]".into(),
            format!("[lsrc]scale={}:{}:flags=lanczos,format=rgba[lraw]", PANEL_W as i32, PANEL_H as i32),
            "[lraw][mk1]alphamerge[lvid]".into(),
            format!("[bg1][lvid]overlay={}:{}:format=auto[v1]", PANEL_L_X, PANEL_Y),
            format!("[1:v]scale={}:{}:flags=lanczos,format=rgba[rraw]", PANEL_W as i32, PANEL_H as i32),
            "[rraw][mk2]alphamerge[rvid]".into(),
            format!("[v1][rvid]overlay={}:{}:format=auto[v2]", PANEL_R_X, PANEL_Y),
            format!("[v2][4:v]overlay={}:{}:format=auto[v3]", PANEL_L_X, PANEL_Y),
            format!("[v3][5:v]overlay={}:{}:format=auto[v4]", PANEL_R_X, PANEL_Y),
        ];
        // «УБИТ» накладываем ДО общего верхнего слоя: затемнение не залезает на колонку VS и карточки
        let mut cur = "v4".to_string();
        if let Some(kk) = killed_k {
            let ov = &dyns[kk];
            let en = match enable_expr(ov.from, ov.to) {
                Some(e) => format!(":enable='{}'", e),
                None => String::new(),
            };
            parts.push(format!("[v4][{}:v]overlay={}:{}:format=auto{}[vk]", 7 + kk, ov.x, ov.y, en));
            cur = "vk".to_string();
        }
        parts.push(format!("[{}][6:v]overlay=0:0:format=auto[v5]", cur));
        cur = "v5".to_string();
        for (k, ov) in dyns.iter().enumerate() {
            if Some(k) == killed_k {
                continue;
            }
            let input_idx = 7 + k;
            let out = format!("vd{}", k);
            let en = match enable_expr(ov.from, ov.to) {
                Some(e) => format!(":enable='{}'", e),
                None => String::new(),
            };
            parts.push(format!("[{}][{}:v]overlay={}:{}:format=auto{}[{}]", cur, input_idx, ov.x, ov.y, en, out));
            cur = out;
        }
        let fc = parts.join(";");

        // ffmpeg обычно не может использовать PNG-вход дважды, поэтому маска идёт через split (уже в fc)
        let attempts = crate::record::video_attempts(quality);
        let mut last_err = String::new();
        for vargs in &attempts {
            let mut cmd = Command::new(&ffmpeg);
            cmd.current_dir(&tmp);
            cmd.args(["-y", "-v", "error", "-i"]).arg(main_file);
            cmd.arg("-i").arg(opp_file);
            for p in [&mask_p, &veil_p, &frame_l_p, &frame_r_p, &base_p] {
                cmd.arg("-i").arg(p);
            }
            for ov in &dyns {
                cmd.arg("-i").arg(&ov.path);
            }
            cmd.args(["-filter_complex", &fc, "-map", &format!("[{}]", cur), "-map", "0:a:0?"]);
            if !vargs.iter().any(|a| a == "-pix_fmt") {
                cmd.args(["-pix_fmt", "yuv420p"]);
            }
            for a in vargs {
                cmd.arg(a);
            }
            for a in crate::record::audio_args(quality) {
                cmd.arg(a);
            }
            cmd.arg("-shortest");
            cmd.args(["-movflags", "+faststart"]).arg(out_file);
            crate::record::hidden(&mut cmd);
            let res = cmd.output();
            let ok = res.as_ref().map(|o| o.status.success()).unwrap_or(false)
                && out_file.exists()
                && out_file.metadata().map(|m| m.len()).unwrap_or(0) >= 1000;
            if ok {
                return Ok(crate::record::ffprobe_duration(&crate::paths::ffprobe_exe(), out_file));
            }
            last_err = match &res {
                Ok(o) => String::from_utf8_lossy(&o.stderr).chars().take(500).collect(),
                Err(e) => format!("ffmpeg: {}", e),
            };
            let _ = std::fs::remove_file(out_file);
        }
        Err(format!("E · Arena Glass не собрался: {}", last_err))
    })();
    let _ = std::fs::remove_dir_all(&tmp);
    run
}

#[cfg(test)]
mod tests {
    use super::*;

    fn demo_spec() -> DuelSpec {
        DuelSpec {
            map: "de_mirage".into(),
            round: 30,
            kind: "4K".into(),
            player: "antkvasens".into(),
            player_level: Some(10),
            player_elo: Some(2092.0),
            right: vec![
                DuelSide { name: "ShamaLev2009".into(), sub: "жертва 1-го кила".into(), until: Some(4.9), level: Some(7), elo: Some(1510.0) },
                DuelSide { name: "mr_dendyomg".into(), sub: "жертва 2-го кила".into(), until: None, level: Some(5), elo: Some(1074.0) },
            ],
            timeline: vec![
                DuelKill { victim: "ShamaLev2009".into(), tag: "HS".into(), time: 5.0 },
                DuelKill { victim: "mr_dendyomg".into(), tag: String::new(), time: 14.0 },
                DuelKill { victim: "krackerz".into(), tag: String::new(), time: 15.1 },
                DuelKill { victim: "Roddgek".into(), tag: "HS".into(), time: 15.95 },
            ],
            last_death: Some(16.0),
            clutch: 3,
            duration: 19.5,
        }
    }

    #[test]
    fn state_schedule_splits_by_kill_times() {
        let s = demo_spec();
        let times: Vec<f64> = s.timeline.iter().map(|k| (k.time - 0.04).max(0.0)).collect();
        let sch = state_schedule(&times, 19.5);
        assert_eq!(sch.len(), 5);
        assert_eq!(sch[0].0, 0);
        assert_eq!(sch[4].0, 4);
        assert!((sch[0].1 - 0.0).abs() < 1e-6 && (sch[0].2.unwrap() - 4.96).abs() < 1e-3);
        assert_eq!(sch[4].2, None);
    }

    #[test]
    fn tags_and_pills() {
        let mut s = demo_spec();
        assert_eq!(s.map_upper(), "DE_MIRAGE");
        assert_eq!(s.timeline_pill(), "4K · CLUTCH 1v3");
        assert_eq!(s.timeline_count_label(), "4 УБИЙСТВА");
        s.kind = "FUNNY".into();
        s.clutch = 0;
        s.timeline = vec![DuelKill { victim: "antkvasens".into(), tag: "СМЕРТЬ".into(), time: 0.0 }];
        assert_eq!(s.timeline_pill(), "СМЕРТЬ · 2 POV");
        assert_eq!(s.timeline_count_label(), "СМЕРТЬ");
        assert_eq!(plural_kills(1), "УБИЙСТВО");
        assert_eq!(plural_kills(2), "УБИЙСТВА");
        assert_eq!(plural_kills(5), "УБИЙСТВ");
    }

    #[test]
    fn faceit_stats_reads_level_and_elo() {
        let mut m = HashMap::new();
        m.insert("1".into(), FaceitEntry { level: Some(10.0), elo: Some(2092.0), source: Some("faceit".into()), ..Default::default() });
        m.insert("2".into(), FaceitEntry { level: Some(7.0), elo: Some(1510.0), source: Some("steam".into()), ..Default::default() });
        assert_eq!(faceit_stats(&m, "1"), (Some(10), Some(2092.0)));
        assert_eq!(faceit_stats(&m, "2"), (None, None));
        assert_eq!(faceit_stats(&m, "x"), (None, None));
    }

    #[test]
    fn layers_render_to_valid_pngs() {
        let fonts = Fonts::load().expect("fonts");
        let s = demo_spec();
        let dir = std::env::temp_dir().join(format!("hltc_duel_layers_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for (name, c) in [
            ("mask", render_mask()),
            ("veil", render_veil()),
            ("frame_l", render_panel_frame(true)),
            ("frame_r", render_panel_frame(false)),
            ("base", render_top_base(&fonts, &s)),
            ("pips", render_pips(false, 4, 2)),
            ("tl", render_timeline_state(&fonts, &s, 2)),
            ("killed", render_killed(&fonts, &s)),
            ("card", render_right_card(&fonts, &s.right[0], &s, false)),
        ] {
            let p = dir.join(format!("{}.png", name));
            c.save(&p).expect("save png");
            let bytes = std::fs::read(&p).unwrap();
            let img = decode_png_rgba(&bytes).expect("decode png");
            assert_eq!((img.w, img.h), (c.w, c.h), "{}", name);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
