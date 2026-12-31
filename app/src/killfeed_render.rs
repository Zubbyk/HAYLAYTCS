//! ARENA Glass — рендер строк кастомного киллфида в PNG (по одной картинке на событие).
//!
//! Строка целиком рисуется в Rust в 3× разрешении и уменьшается box-фильтром:
//! стеклянная капсула с градиентом и боковыми неоновыми полосами в цветах уровней,
//! гранёные бейджи уровней FACEIT (цифра запечена в картинку и центрируется по ink-bbox),
//! ник и чип оружия шрифтом Onest Bold, кружки-модификаторы в стиле CS2 и точка-разделитель.
//! Готовый PNG накладывается ffmpeg одним overlay на строку.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use ab_glyph::{point, Font, FontArc, GlyphId, PxScale, ScaleFont};

use super::killfeed::{level_rgb, modifier_icons, KillfeedRow};

// --------------------------- Размеры ARENA Glass (1080p) ---------------------------

const ROW_H: f32 = 60.0;
const ROW_GAP: f32 = 8.0;
const MARGIN_R: f32 = 24.0;
const MARGIN_T: f32 = 24.0;
const ROW_RADIUS: f32 = 14.0;
const PAD_X: f32 = 15.0;
const GAP: f32 = 10.0;

const BADGE: f32 = 38.0;
const BADGE_RADIUS: f32 = 11.0;
const BADGE_GLOW: f32 = 10.0;
const BADGE_BORDER: f32 = 1.5;

const NAME_SIZE: f32 = 24.0;
const NAME_TRACKING: f32 = -0.01; // em, как в CSS
const WEAPON_SIZE: f32 = 17.0;
const WEAPON_TRACKING: f32 = 0.02; // em
const WEAPON_PAD_X: f32 = 10.0;
const WEAPON_PAD_TOP: f32 = 6.0;
const WEAPON_PAD_BOTTOM: f32 = 5.0;
const WEAPON_RADIUS: f32 = 8.0;
const WEAPON_MARGIN: f32 = 2.0;
const WEAPON_BORDER: f32 = 1.0;

const MOD_SIZE: f32 = 34.0;
const MOD_ICON: f32 = 25.0;
const MOD_GAP: f32 = 6.0;
const MOD_MARGIN: f32 = 2.0;

const DOT_SIZE: f32 = 4.0;
const DOT_MARGIN: f32 = 2.0;

/// Прозрачные поля PNG под внешнюю тень (не входят в геометрию строки 60px).
const SHADOW_PAD: f32 = 12.0;
/// Суперсэмплинг: всё рисуется в 3× и уменьшается box-фильтром 3×3.
const SS: f32 = 3.0;

pub(crate) const ONEST_BOLD: &[u8] = include_bytes!("../assets/killfeed/onest-bold.ttf");
const ICON_HS: &[u8] = include_bytes!("../assets/killfeed/hs.png");
const ICON_SMOKE: &[u8] = include_bytes!("../assets/killfeed/smoke.png");
const ICON_WB: &[u8] = include_bytes!("../assets/killfeed/wb.png");
const ICON_NS: &[u8] = include_bytes!("../assets/killfeed/ns.png");

const COLOR_WHITE: [u8; 3] = [0xFF, 0xFF, 0xFF];
const COLOR_LIME: [u8; 3] = [0xC9, 0xFF, 0x2F];

// --------------------------- PNG enc/dec ---------------------------

fn png_chunk(out: &mut Vec<u8>, typ: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(typ);
    out.extend_from_slice(data);
    let mut crc = flate2::Crc::new();
    crc.update(typ);
    crc.update(data);
    out.extend_from_slice(&crc.sum().to_be_bytes());
}

pub(crate) fn write_png_rgba(path: &Path, w: u32, h: u32, pixels: &[u8]) -> Result<(), String> {
    use flate2::write::ZlibEncoder;
    use flate2::Compression;
    let mut raw = Vec::with_capacity((w as usize * 4 + 1) * h as usize);
    for y in 0..h as usize {
        raw.push(0u8);
        let s = y * w as usize * 4;
        raw.extend_from_slice(&pixels[s..s + w as usize * 4]);
    }
    let mut enc = ZlibEncoder::new(Vec::new(), Compression::fast());
    enc.write_all(&raw).map_err(|e| format!("png: {}", e))?;
    let idat = enc.finish().map_err(|e| format!("png: {}", e))?;
    let mut out = Vec::new();
    out.extend_from_slice(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    png_chunk(&mut out, b"IHDR", &ihdr);
    png_chunk(&mut out, b"IDAT", &idat);
    png_chunk(&mut out, b"IEND", &[]);
    std::fs::write(path, out).map_err(|e| format!("Не записать {}: {}", path.display(), e))
}

#[derive(Clone)]
pub(crate) struct RgbaImage {
    pub(crate) w: usize,
    pub(crate) h: usize,
    pub(crate) px: Vec<u8>,
}

fn be_u32(b: &[u8], off: usize) -> u32 {
    u32::from_be_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}

fn paeth(a: i32, b: i32, c: i32) -> i32 {
    let p = a + b - c;
    let pa = (p - a).abs();
    let pb = (p - b).abs();
    let pc = (p - c).abs();
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

/// Минимальный декодер PNG (8-bit RGBA, non-interlaced) для встроенных иконок модификаторов.
pub(crate) fn decode_png_rgba(bytes: &[u8]) -> Result<RgbaImage, String> {
    if bytes.len() < 8 || &bytes[..8] != b"\x89PNG\r\n\x1a\n" {
        return Err("не PNG".into());
    }
    let mut pos = 8usize;
    let (mut w, mut h, mut bit, mut ct, mut interlace) = (0u32, 0u32, 0u8, 0u8, 0u8);
    let mut idat: Vec<u8> = Vec::new();
    while pos + 12 <= bytes.len() {
        let len = be_u32(bytes, pos) as usize;
        if pos + 12 + len > bytes.len() {
            return Err("обрезанный PNG".into());
        }
        let typ = &bytes[pos + 4..pos + 8];
        let data = &bytes[pos + 8..pos + 8 + len];
        match typ {
            b"IHDR" => {
                if len < 13 {
                    return Err("битый IHDR".into());
                }
                w = be_u32(data, 0);
                h = be_u32(data, 4);
                bit = data[8];
                ct = data[9];
                interlace = data[12];
            }
            b"IDAT" => idat.extend_from_slice(data),
            b"IEND" => break,
            _ => {}
        }
        pos += 12 + len;
    }
    if bit != 8 || ct != 6 || interlace != 0 || w == 0 || h == 0 {
        return Err(format!("PNG не поддерживается (bit={}, type={}, interlace={})", bit, ct, interlace));
    }
    let mut dec = flate2::read::ZlibDecoder::new(&idat[..]);
    let mut raw = Vec::new();
    dec.read_to_end(&mut raw).map_err(|e| format!("png zlib: {}", e))?;
    let stride = w as usize * 4;
    if raw.len() < (stride + 1) * h as usize {
        return Err("PNG: мало данных".into());
    }
    let mut out = vec![0u8; stride * h as usize];
    let mut prev = vec![0u8; stride];
    let mut p = 0usize;
    for y in 0..h as usize {
        let ft = raw[p];
        p += 1;
        let mut row = raw[p..p + stride].to_vec();
        p += stride;
        let bpp = 4usize;
        match ft {
            0 => {}
            1 => {
                for i in bpp..stride {
                    row[i] = row[i].wrapping_add(row[i - bpp]);
                }
            }
            2 => {
                for i in 0..stride {
                    row[i] = row[i].wrapping_add(prev[i]);
                }
            }
            3 => {
                for i in 0..stride {
                    let left = if i >= bpp { row[i - bpp] as i32 } else { 0 };
                    row[i] = row[i].wrapping_add(((left + prev[i] as i32) / 2) as u8);
                }
            }
            4 => {
                for i in 0..stride {
                    let left = if i >= bpp { row[i - bpp] as i32 } else { 0 };
                    let up = prev[i] as i32;
                    let ul = if i >= bpp { prev[i - bpp] as i32 } else { 0 };
                    row[i] = row[i].wrapping_add(paeth(left, up, ul) as u8);
                }
            }
            _ => return Err(format!("PNG: неизвестный фильтр {}", ft)),
        }
        out[y * stride..(y + 1) * stride].copy_from_slice(&row);
        prev = row;
    }
    Ok(RgbaImage { w: w as usize, h: h as usize, px: out })
}

// --------------------------- Цвет и геометрия ---------------------------

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn mix_rgb(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        lerp(a[0] as f32, b[0] as f32, t).round().clamp(0.0, 255.0) as u8,
        lerp(a[1] as f32, b[1] as f32, t).round().clamp(0.0, 255.0) as u8,
        lerp(a[2] as f32, b[2] as f32, t).round().clamp(0.0, 255.0) as u8,
    ]
}

/// Signed distance до скруглённого прямоугольника (в единицах design-px).
fn round_rect_sdf(px: f32, py: f32, x: f32, y: f32, w: f32, h: f32, r: f32) -> f32 {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    let cx = x + w / 2.0;
    let cy = y + h / 2.0;
    let qx = (px - cx).abs() - (w / 2.0 - r);
    let qy = (py - cy).abs() - (h / 2.0 - r);
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r
}

fn circle_sdf(px: f32, py: f32, cx: f32, cy: f32, r: f32) -> f32 {
    let dx = px - cx;
    let dy = py - cy;
    (dx * dx + dy * dy).sqrt() - r
}

/// Покрытие пикселя 3×-буфера по SDF: 1 внутри, 0 снаружи, плавно на границе.
fn cov(sd: f32) -> f32 {
    (0.5 - sd * SS).clamp(0.0, 1.0)
}

/// Source-over blending в straight-alpha RGBA буфер.
fn blend_px(buf: &mut [u8], w: usize, h: usize, x: i32, y: i32, color: [u8; 3], alpha: f32) {
    if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 {
        return;
    }
    let a = alpha.clamp(0.0, 1.0);
    if a <= 0.0005 {
        return;
    }
    let i = ((y as usize) * w + x as usize) * 4;
    let da = buf[i + 3] as f32 / 255.0;
    let oa = a + da * (1.0 - a);
    if oa <= 0.0005 {
        return;
    }
    for c in 0..3 {
        let sc = color[c] as f32 / 255.0;
        let dc = buf[i + c] as f32 / 255.0;
        let oc = (sc * a + dc * da * (1.0 - a)) / oa;
        buf[i + c] = (oc * 255.0).round().clamp(0.0, 255.0) as u8;
    }
    buf[i + 3] = (oa * 255.0).round().clamp(0.0, 255.0) as u8;
}

// --------------------------- Текст (Onest Bold через ab_glyph) ---------------------------

/// PxScale для CSS font-size: в CSS 1em = size px, а ab_glyph масштабирует ascent-descent.
fn css_scale(font: &FontArc, size_px: f32) -> PxScale {
    let upem = font.units_per_em().unwrap_or(1000.0);
    let ratio = font.height_unscaled() / upem;
    PxScale::from(size_px * ratio)
}

/// Ширина текста в design-px (advance + kerning + letter-spacing после каждого символа, как в CSS).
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

/// Базовая линия для CSS line-height (одна строка) внутри бокса высоты line_height.
fn line_baseline(font: &FontArc, size_px: f32, line_height: f32, line_top: f32) -> f32 {
    let sf = font.as_scaled(css_scale(font, size_px));
    line_top + (line_height - (sf.ascent() - sf.descent())) / 2.0 + sf.ascent()
}

fn draw_text_at(
    buf: &mut [u8],
    w: usize,
    h: usize,
    font: &FontArc,
    text: &str,
    size_px: f32,
    tracking_em: f32,
    color: [u8; 3],
    pen_x: f32,
    baseline_y: f32,
    alpha: f32,
) {
    let scale = css_scale(font, size_px * SS);
    let scaled = font.as_scaled(scale);
    let spacing = size_px * SS * tracking_em;
    let ids: Vec<GlyphId> = text.chars().map(|c| scaled.glyph_id(c)).collect();
    let mut pen = pen_x * SS;
    let baseline = baseline_y * SS;
    for (i, id) in ids.iter().enumerate() {
        let glyph = id.with_scale_and_position(scale, point(pen, baseline));
        if let Some(outline) = scaled.outline_glyph(glyph) {
            let b = outline.px_bounds();
            let ox = b.min.x.round() as i32;
            let oy = b.min.y.round() as i32;
            outline.draw(|gx, gy, c| {
                blend_px(buf, w, h, ox + gx as i32, oy + gy as i32, color, c * alpha);
            });
        }
        pen += scaled.h_advance(*id) + spacing;
        if let Some(next) = ids.get(i + 1) {
            pen += scaled.kern(*id, *next);
        }
    }
}

/// Нарисовать текст так, чтобы центр его чернил (ink-bbox) попал точно в (cx, cy) design-px.
/// Именно это выравнивает цифры уровней «1»…«10» и «?» без ручных сдвигов.
fn draw_text_centered(
    buf: &mut [u8],
    w: usize,
    h: usize,
    font: &FontArc,
    text: &str,
    size_px: f32,
    tracking_em: f32,
    color: [u8; 3],
    cx: f32,
    cy: f32,
) {
    let scale = css_scale(font, size_px * SS);
    let scaled = font.as_scaled(scale);
    let spacing = size_px * SS * tracking_em;
    let ids: Vec<GlyphId> = text.chars().map(|c| scaled.glyph_id(c)).collect();
    if ids.is_empty() {
        return;
    }
    // 1) считаем ink-bbox от baseline в (0,0)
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
        return;
    }
    let ink_cx = (min_x + max_x) / 2.0;
    let ink_cy = (min_y + max_y) / 2.0;
    let start_pen = cx * SS - ink_cx;
    let baseline = cy * SS - ink_cy;
    // 2) рисуем с вычисленным сдвигом
    let mut pen = start_pen;
    for (i, id) in ids.iter().enumerate() {
        let glyph = id.with_scale_and_position(scale, point(pen, baseline));
        if let Some(outline) = scaled.outline_glyph(glyph) {
            let b = outline.px_bounds();
            let ox = b.min.x.round() as i32;
            let oy = b.min.y.round() as i32;
            outline.draw(|gx, gy, c| {
                blend_px(buf, w, h, ox + gx as i32, oy + gy as i32, color, c);
            });
        }
        pen += scaled.h_advance(*id) + spacing;
        if let Some(next) = ids.get(i + 1) {
            pen += scaled.kern(*id, *next);
        }
    }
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

// --------------------------- Раскладка строки ---------------------------

struct RowLayout {
    killer: String,
    victim: String,
    weapon: String,
    icons: Vec<&'static str>,
    row_w: f32,
    killer_badge_x: f32,
    killer_x: f32,
    chip_x: f32,
    chip_w: f32,
    icons_x: f32,
    dot_cx: f32,
    victim_badge_x: f32,
    victim_x: f32,
    baseline_name: f32,
    baseline_weapon: f32,
}

fn layout_row(font: &FontArc, row: &KillfeedRow) -> RowLayout {
    let killer = clean_display(&row.killer_name, 16);
    let victim = clean_display(&row.victim_name, 16);
    let weapon = {
        let w = row.weapon.trim();
        if w.is_empty() {
            "—".to_string()
        } else {
            w.to_string()
        }
    };
    let icons = modifier_icons(&row.tags);
    let killer_w = text_width(font, &killer, NAME_SIZE, NAME_TRACKING);
    let victim_w = text_width(font, &victim, NAME_SIZE, NAME_TRACKING);
    let weapon_w = text_width(font, &weapon, WEAPON_SIZE, WEAPON_TRACKING);
    // box-sizing:border-box → content + padding 10+10 + border 1+1
    let chip_w = weapon_w + 2.0 * WEAPON_PAD_X + 2.0 * WEAPON_BORDER;
    let chip_y = (ROW_H - (WEAPON_SIZE + WEAPON_PAD_TOP + WEAPON_PAD_BOTTOM + 2.0 * WEAPON_BORDER)) / 2.0;

    let mut x = PAD_X;
    let killer_badge_x = x;
    x += BADGE + GAP;
    let killer_x = x;
    x += killer_w + GAP;
    let chip_x = x + WEAPON_MARGIN;
    x = chip_x + chip_w + WEAPON_MARGIN + GAP;
    let mut icons_x = 0.0f32;
    if !icons.is_empty() {
        icons_x = x + MOD_MARGIN;
        x = icons_x
            + icons.len() as f32 * MOD_SIZE
            + (icons.len() as f32 - 1.0) * MOD_GAP
            + MOD_MARGIN
            + GAP;
    }
    let dot_cx = x + DOT_MARGIN + DOT_SIZE / 2.0;
    x += DOT_MARGIN + DOT_SIZE + DOT_MARGIN + GAP;
    let victim_badge_x = x;
    x += BADGE + GAP;
    let victim_x = x;
    x += victim_w + PAD_X;
    let row_w = x.ceil().max(180.0);

    // baseline как в CSS: span 24px с line-height:1 по центру 60px строки;
    // текст в чипе 17px с padding-top 6 + border 1 внутри чипа высоты 30px.
    let baseline_name = line_baseline(font, NAME_SIZE, NAME_SIZE, (ROW_H - NAME_SIZE) / 2.0);
    let weapon_line_top = chip_y + WEAPON_BORDER + WEAPON_PAD_TOP;
    let baseline_weapon = line_baseline(font, WEAPON_SIZE, WEAPON_SIZE, weapon_line_top);

    RowLayout {
        killer,
        victim,
        weapon,
        icons,
        row_w,
        killer_badge_x,
        killer_x,
        chip_x,
        chip_w,
        icons_x,
        dot_cx,
        victim_badge_x,
        victim_x,
        baseline_name,
        baseline_weapon,
    }
}

// --------------------------- Отрисовка строки ---------------------------

fn draw_level_badge(buf: &mut [u8], w: usize, h: usize, row_w: f32, font: &FontArc, x: f32, y: f32, level: Option<i64>) {
    let color = level_rgb(level);
    let bx = x;
    let by = y;
    // 1) мягкое цветное свечение вокруг бейджа (box-shadow 0 0 16px)
    let gx0 = (((bx - BADGE_GLOW) * SS).floor() as i32).max(0);
    let gx1 = (((bx + BADGE + BADGE_GLOW) * SS).ceil() as i32).min(w as i32 - 1);
    let gy0 = (((by - BADGE_GLOW) * SS).floor() as i32).max(0);
    let gy1 = (((by + BADGE + BADGE_GLOW) * SS).ceil() as i32).min(h as i32 - 1);
    for py in gy0..=gy1 {
        for px in gx0..=gx1 {
            let fx = (px as f32 + 0.5) / SS;
            let fy = (py as f32 + 0.5) / SS;
            let cap_cov = cov(round_rect_sdf(fx, fy, 0.0, 0.0, row_w, ROW_H, ROW_RADIUS));
            if cap_cov <= 0.001 {
                continue;
            }
            let sd = round_rect_sdf(fx, fy, bx, by, BADGE, BADGE, BADGE_RADIUS);
            let d = sd.max(0.0);
            let glow = 0.40 * (-(d * d) / (5.5 * 5.5)).exp();
            if glow > 0.002 {
                blend_px(buf, w, h, px, py, color, glow * cap_cov);
            }
        }
    }
    // 2) сам бейдж: градиент 145deg, рамка 1.5px, верхний блик и цифра
    let x0 = ((bx - 1.0) * SS).floor() as i32;
    let x1 = ((bx + BADGE + 1.0) * SS).ceil() as i32;
    let y0 = ((by - 1.0) * SS).floor() as i32;
    let y1 = ((by + BADGE + 1.0) * SS).ceil() as i32;
    let top_color = mix_rgb(color, [0x14, 0x1B, 0x26], 0.56); // 44% level + 56% #141b26
    let bottom_color = [0x09u8, 0x0C, 0x11];
    let border_color = mix_rgb(color, COLOR_WHITE, 0.10);
    let dir_x = 145.0f32.to_radians().sin(); // 0.5736
    let dir_y = -145.0f32.to_radians().cos(); // 0.8192
    let proj_len = dir_x * BADGE + dir_y * BADGE;
    for py in y0..=y1 {
        for px in x0..=x1 {
            let fx = (px as f32 + 0.5) / SS;
            let fy = (py as f32 + 0.5) / SS;
            let sd = round_rect_sdf(fx, fy, bx, by, BADGE, BADGE, BADGE_RADIUS);
            let c = cov(sd);
            if c <= 0.001 {
                continue;
            }
            let proj = (fx - bx) * dir_x + (fy - by) * dir_y;
            let t = (proj / proj_len / 0.78).clamp(0.0, 1.0);
            let fill = mix_rgb(top_color, bottom_color, t);
            blend_px(buf, w, h, px, py, fill, c);
            // рамка: разница покрытий внешнего и внутреннего скругления
            let sd_in = round_rect_sdf(
                fx,
                fy,
                bx + BADGE_BORDER,
                by + BADGE_BORDER,
                BADGE - 2.0 * BADGE_BORDER,
                BADGE - 2.0 * BADGE_BORDER,
                (BADGE_RADIUS - BADGE_BORDER).max(0.0),
            );
            let inner_cov = cov(sd_in);
            let border_cov = (c - inner_cov).max(0.0);
            if border_cov > 0.001 {
                blend_px(buf, w, h, px, py, border_color, border_cov);
            }
            // inset 0 1px 0 rgba(255,255,255,.30) — тонкий блик по верху внутри рамки
            if inner_cov > 0.001 {
                let local = fy - (by + BADGE_BORDER);
                if local >= 0.0 && local < 1.6 {
                    let a = 0.28 * (1.0 - local / 1.6) * inner_cov;
                    blend_px(buf, w, h, px, py, COLOR_WHITE, a);
                }
            }
        }
    }
    // 3) цифра уровня белым: ink-bbox ровно по центру бейджа
    let digit = level.map(|n| n.to_string()).unwrap_or_else(|| "?".to_string());
    draw_text_centered(buf, w, h, font, &digit, 21.0, 0.0, COLOR_WHITE, bx + BADGE / 2.0, by + BADGE / 2.0);
}

fn draw_icon(
    buf: &mut [u8],
    w: usize,
    h: usize,
    icon: &RgbaImage,
    dst_x: f32,
    dst_y: f32,
    dst_w: f32,
    dst_h: f32,
) {
    let x0 = ((dst_x * SS).floor() as i32).max(0);
    let x1 = ((dst_x + dst_w) * SS).ceil() as i32;
    let y0 = ((dst_y * SS).floor() as i32).max(0);
    let y1 = ((dst_y + dst_h) * SS).ceil() as i32;
    let iw = icon.w as f32;
    let ih = icon.h as f32;
    for py in y0..y1 {
        for px in x0..x1 {
            let fx = (px as f32 + 0.5) / SS;
            let fy = (py as f32 + 0.5) / SS;
            let u = ((fx - dst_x) / dst_w * iw - 0.5).clamp(0.0, iw - 1.0);
            let v = ((fy - dst_y) / dst_h * ih - 0.5).clamp(0.0, ih - 1.0);
            let ix = u.floor() as usize;
            let iy = v.floor() as usize;
            let ix1 = (ix + 1).min(icon.w - 1);
            let iy1 = (iy + 1).min(icon.h - 1);
            let tx = u - ix as f32;
            let ty = v - iy as f32;
            let mut pr = 0.0f32;
            let mut pg = 0.0f32;
            let mut pb = 0.0f32;
            let mut pa = 0.0f32;
            for (sx, sy, wt) in [
                (ix, iy, (1.0 - tx) * (1.0 - ty)),
                (ix1, iy, tx * (1.0 - ty)),
                (ix, iy1, (1.0 - tx) * ty),
                (ix1, iy1, tx * ty),
            ] {
                let i = (sy * icon.w + sx) * 4;
                let a = icon.px[i + 3] as f32 / 255.0 * wt;
                pr += icon.px[i] as f32 / 255.0 * a;
                pg += icon.px[i + 1] as f32 / 255.0 * a;
                pb += icon.px[i + 2] as f32 / 255.0 * a;
                pa += a;
            }
            if pa > 0.001 {
                let col = [
                    (pr / pa * 255.0).round().clamp(0.0, 255.0) as u8,
                    (pg / pa * 255.0).round().clamp(0.0, 255.0) as u8,
                    (pb / pa * 255.0).round().clamp(0.0, 255.0) as u8,
                ];
                blend_px(buf, w, h, px, py, col, pa);
            }
        }
    }
}

fn draw_mod_circle(buf: &mut [u8], w: usize, h: usize, icon: &RgbaImage, x: f32, y: f32) {
    let cx = x + MOD_SIZE / 2.0;
    let cy = y + MOD_SIZE / 2.0;
    let r = MOD_SIZE / 2.0;
    let x0 = ((x - 1.0) * SS).floor() as i32;
    let x1 = ((x + MOD_SIZE + 1.0) * SS).ceil() as i32;
    let y0 = ((y - 1.0) * SS).floor() as i32;
    let y1 = ((y + MOD_SIZE + 1.0) * SS).ceil() as i32;
    for py in y0..=y1 {
        for px in x0..=x1 {
            let fx = (px as f32 + 0.5) / SS;
            let fy = (py as f32 + 0.5) / SS;
            let sd = circle_sdf(fx, fy, cx, cy, r);
            let c = cov(sd);
            if c <= 0.001 {
                continue;
            }
            blend_px(buf, w, h, px, py, COLOR_WHITE, 0.055 * c);
            let inner_cov = cov(circle_sdf(fx, fy, cx, cy, r - 1.0));
            let bcov = (c - inner_cov).max(0.0);
            if bcov > 0.001 {
                blend_px(buf, w, h, px, py, COLOR_WHITE, 0.10 * bcov);
            }
            if inner_cov > 0.001 {
                let local = fy - (cy - r + 1.0);
                if local >= 0.0 && local < 1.3 {
                    blend_px(buf, w, h, px, py, COLOR_WHITE, 0.12 * (1.0 - local / 1.3) * inner_cov);
                }
            }
        }
    }
    let icon_off = (MOD_SIZE - MOD_ICON) / 2.0;
    draw_icon(buf, w, h, icon, x + icon_off, y + icon_off, MOD_ICON, MOD_ICON);
}

/// Нарисовать содержимое строки в 1× (row_w × 60, RGBA straight alpha).
fn render_row_content(
    row: &KillfeedRow,
    layout: &RowLayout,
    font: &FontArc,
    icons: &HashMap<&'static str, RgbaImage>,
) -> Vec<u8> {
    let w = layout.row_w.ceil() as usize;
    let h = ROW_H as usize;
    let w3 = w * SS as usize;
    let h3 = h * SS as usize;
    let mut buf = vec![0u8; w3 * h3 * 4];
    let row_w = layout.row_w;
    let ck = level_rgb(row.killer_level);
    let cv = level_rgb(row.victim_level);

    // 1) капсула: градиент 135deg rgba(22,30,43,.82) → rgba(8,11,17,.72), рамка rgba(255,255,255,.15)
    let c1 = [22u8, 30, 43];
    let c2 = [8u8, 11, 17];
    for y in 0..h3 as i32 {
        for x in 0..w3 as i32 {
            let fx = (x as f32 + 0.5) / SS;
            let fy = (y as f32 + 0.5) / SS;
            let sd = round_rect_sdf(fx, fy, 0.0, 0.0, row_w, ROW_H, ROW_RADIUS);
            let outer = cov(sd);
            if outer <= 0.001 {
                continue;
            }
            let t = ((fx + fy) / (row_w + ROW_H)).clamp(0.0, 1.0);
            let base = mix_rgb(c1, c2, t);
            let base_a = lerp(0.82, 0.72, t) * outer;
            blend_px(&mut buf, w3, h3, x, y, base, base_a);
            let inner_sd = round_rect_sdf(fx, fy, 1.0, 1.0, row_w - 2.0, ROW_H - 2.0, ROW_RADIUS - 1.0);
            let inner = cov(inner_sd);
            let border_cov = (outer - inner).max(0.0);
            if border_cov > 0.001 {
                blend_px(&mut buf, w3, h3, x, y, COLOR_WHITE, 0.15 * border_cov);
            }
        }
    }

    // 2) боковые неоновые полосы + свечение (clipped by capsule)
    for (side_left, color) in [(true, ck), (false, cv)] {
        let bx = if side_left { 0.0 } else { row_w - 3.0 };
        let by = 9.0;
        let bw = 3.0;
        let bh = ROW_H - 18.0;
        let gx0 = (((bx - 14.0) * SS).floor() as i32).max(0);
        let gx1 = (((bx + bw + 14.0) * SS).ceil() as i32).min(w3 as i32 - 1);
        let gy0 = (((by - 14.0) * SS).floor() as i32).max(0);
        let gy1 = (((by + bh + 14.0) * SS).ceil() as i32).min(h3 as i32 - 1);
        for py in gy0..=gy1 {
            for px in gx0..=gx1 {
                let fx = (px as f32 + 0.5) / SS;
                let fy = (py as f32 + 0.5) / SS;
                let cap = cov(round_rect_sdf(fx, fy, 0.0, 0.0, row_w, ROW_H, ROW_RADIUS));
                if cap <= 0.001 {
                    continue;
                }
                let sd = round_rect_sdf(fx, fy, bx, by, bw, bh, 1.5);
                let d = sd.max(0.0);
                let glow = 0.55 * (-(d * d) / (4.6 * 4.6)).exp();
                if glow > 0.002 {
                    blend_px(&mut buf, w3, h3, px, py, color, glow * cap);
                }
                let bar_cov = cov(sd) * cap;
                if bar_cov > 0.001 {
                    blend_px(&mut buf, w3, h3, px, py, color, bar_cov);
                }
            }
        }
    }

    // 3) чип оружия: фон rgba(201,255,47,.07), рамка 1px rgba(201,255,47,.20), радиус 8
    let chip_h = WEAPON_SIZE + WEAPON_PAD_TOP + WEAPON_PAD_BOTTOM + 2.0 * WEAPON_BORDER;
    let chip_y = (ROW_H - chip_h) / 2.0;
    let cx0 = ((layout.chip_x - 1.0) * SS).floor() as i32;
    let cx1 = ((layout.chip_x + layout.chip_w + 1.0) * SS).ceil() as i32;
    let cy0 = ((chip_y - 1.0) * SS).floor() as i32;
    let cy1 = ((chip_y + chip_h + 1.0) * SS).ceil() as i32;
    for py in cy0..=cy1 {
        for px in cx0..=cx1 {
            let fx = (px as f32 + 0.5) / SS;
            let fy = (py as f32 + 0.5) / SS;
            let sd = round_rect_sdf(fx, fy, layout.chip_x, chip_y, layout.chip_w, chip_h, WEAPON_RADIUS);
            let c = cov(sd);
            if c <= 0.001 {
                continue;
            }
            blend_px(&mut buf, w3, h3, px, py, COLOR_LIME, 0.07 * c);
            let sd_in = round_rect_sdf(
                fx,
                fy,
                layout.chip_x + WEAPON_BORDER,
                chip_y + WEAPON_BORDER,
                layout.chip_w - 2.0 * WEAPON_BORDER,
                chip_h - 2.0 * WEAPON_BORDER,
                (WEAPON_RADIUS - WEAPON_BORDER).max(0.0),
            );
            let border_cov = (c - cov(sd_in)).max(0.0);
            if border_cov > 0.001 {
                blend_px(&mut buf, w3, h3, px, py, COLOR_LIME, 0.20 * border_cov);
            }
        }
    }

    // 4) бейджи уровней
    let badge_y = (ROW_H - BADGE) / 2.0;
    draw_level_badge(&mut buf, w3, h3, row_w, font, layout.killer_badge_x, badge_y, row.killer_level);
    draw_level_badge(&mut buf, w3, h3, row_w, font, layout.victim_badge_x, badge_y, row.victim_level);

    // 5) иконки-модификаторы в стеклянных кружках
    let mod_y = (ROW_H - MOD_SIZE) / 2.0;
    for (i, name) in layout.icons.iter().enumerate() {
        let x = layout.icons_x + i as f32 * (MOD_SIZE + MOD_GAP);
        if let Some(icon) = icons.get(name) {
            draw_mod_circle(&mut buf, w3, h3, icon, x, mod_y);
        }
    }

    // 6) точка-разделитель перед бейджем жертвы
    {
        let cxd = layout.dot_cx;
        let cyd = ROW_H / 2.0;
        let r = DOT_SIZE / 2.0;
        let x0 = ((cxd - r - 1.0) * SS).floor() as i32;
        let x1 = ((cxd + r + 1.0) * SS).ceil() as i32;
        let y0 = ((cyd - r - 1.0) * SS).floor() as i32;
        let y1 = ((cyd + r + 1.0) * SS).ceil() as i32;
        for py in y0..=y1 {
            for px in x0..=x1 {
                let fx = (px as f32 + 0.5) / SS;
                let fy = (py as f32 + 0.5) / SS;
                let c = cov(circle_sdf(fx, fy, cxd, cyd, r));
                if c > 0.001 {
                    blend_px(&mut buf, w3, h3, px, py, COLOR_WHITE, 0.22 * c);
                }
            }
        }
    }

    // 7) текст: ники (белые 24px) и оружие (лаймовое 17px) — общие базовые линии
    draw_text_at(
        &mut buf,
        w3,
        h3,
        font,
        &layout.killer,
        NAME_SIZE,
        NAME_TRACKING,
        COLOR_WHITE,
        layout.killer_x,
        layout.baseline_name,
        1.0,
    );
    draw_text_at(
        &mut buf,
        w3,
        h3,
        font,
        &layout.weapon,
        WEAPON_SIZE,
        WEAPON_TRACKING,
        COLOR_LIME,
        layout.chip_x + WEAPON_BORDER + WEAPON_PAD_X,
        layout.baseline_weapon,
        1.0,
    );
    draw_text_at(
        &mut buf,
        w3,
        h3,
        font,
        &layout.victim,
        NAME_SIZE,
        NAME_TRACKING,
        COLOR_WHITE,
        layout.victim_x,
        layout.baseline_name,
        1.0,
    );

    // 8) box-downsample 3× → 1× в premultiplied alpha, чтобы не ловить тёмную кайму
    let mut out = vec![0u8; w * h * 4];
    let n = (SS * SS) as f32;
    for y in 0..h {
        for x in 0..w {
            let mut sa = 0.0f32;
            let mut sr = 0.0f32;
            let mut sg = 0.0f32;
            let mut sb = 0.0f32;
            for dy in 0..3usize {
                for dx in 0..3usize {
                    let i = (((y * 3 + dy) * w3 + x * 3 + dx) * 4) as usize;
                    let a = buf[i + 3] as f32 / 255.0;
                    sa += a;
                    sr += buf[i] as f32 / 255.0 * a;
                    sg += buf[i + 1] as f32 / 255.0 * a;
                    sb += buf[i + 2] as f32 / 255.0 * a;
                }
            }
            let a = sa / n;
            let o = (y * w + x) * 4;
            if a > 0.0005 {
                out[o] = (sr / sa * 255.0).round().clamp(0.0, 255.0) as u8;
                out[o + 1] = (sg / sa * 255.0).round().clamp(0.0, 255.0) as u8;
                out[o + 2] = (sb / sa * 255.0).round().clamp(0.0, 255.0) as u8;
                out[o + 3] = (a * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}

/// Добавить прозрачные поля и мягкую тень под капсулой (как box-shadow в демо).
fn compose_with_shadow(content: &[u8], w: usize, h: usize) -> RgbaImage {
    let pad = SHADOW_PAD as usize;
    let big_w = w + 2 * pad;
    let big_h = h + 2 * pad;
    let mut out = vec![0u8; big_w * big_h * 4];
    // тень: смещение вниз на 5px, размытие ~6px, alpha 0.46
    let sx = pad as f32;
    let sy = pad as f32 + 5.0;
    for y in 0..big_h {
        for x in 0..big_w {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            let sd = round_rect_sdf(fx, fy, sx, sy, w as f32, h as f32, ROW_RADIUS);
            let d = sd.max(0.0);
            let a = 0.46 * (-(d * d) / (6.5 * 6.5)).exp();
            if a > 0.003 {
                blend_px(&mut out, big_w, big_h, x as i32, y as i32, [0, 0, 0], a);
            }
        }
    }
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) * 4;
            let a = content[i + 3] as f32 / 255.0;
            if a > 0.001 {
                blend_px(&mut out, big_w, big_h, (x + pad) as i32, (y + pad) as i32, [content[i], content[i + 1], content[i + 2]], a);
            }
        }
    }
    RgbaImage { w: big_w, h: big_h, px: out }
}

// --------------------------- Публичные ассеты для ffmpeg ---------------------------

struct PreparedRow {
    start: f64,
    end: f64,
    slot: usize,
    input_offset: usize,
    /// Ширина видимой капсулы (без SHADOW_PAD), design-px.
    row_w: f32,
}

/// Готовые PNG-строки киллфида во временной папке `_kf_*` (чистится после кодирования).
pub struct ArenaAssets {
    pub dir: PathBuf,
    /// По одному RGBA PNG на строку (капсула 60px + прозрачные поля под тень).
    pub inputs: Vec<PathBuf>,
    rows: Vec<PreparedRow>,
}

fn unique_id() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    format!("{:x}{:x}", nanos as u64, std::process::id())
}

fn load_font() -> Result<FontArc, String> {
    FontArc::try_from_slice(ONEST_BOLD).map_err(|e| format!("шрифт киллфида: {}", e))
}

fn load_icons() -> Result<HashMap<&'static str, RgbaImage>, String> {
    let mut map = HashMap::new();
    for (name, bytes) in [("hs", ICON_HS), ("smoke", ICON_SMOKE), ("wb", ICON_WB), ("ns", ICON_NS)] {
        let img = decode_png_rgba(bytes).map_err(|e| format!("иконка {}: {}", name, e))?;
        map.insert(name, img);
    }
    Ok(map)
}

fn render_row_image(
    row: &KillfeedRow,
    layout: &RowLayout,
    font: &FontArc,
    icons: &HashMap<&'static str, RgbaImage>,
) -> RgbaImage {
    let w = layout.row_w.ceil() as usize;
    let content = render_row_content(row, layout, font, icons);
    compose_with_shadow(&content, w, ROW_H as usize)
}

impl ArenaAssets {
    pub fn prepare(rows: &[KillfeedRow], base_dir: &Path) -> Option<ArenaAssets> {
        if rows.is_empty() {
            return None;
        }
        let dir = base_dir.join(format!("_kf_{}", unique_id()));
        let _ = std::fs::remove_dir_all(&dir);
        if let Err(e) = std::fs::create_dir_all(&dir) {
            eprintln!("[killfeed] не создать {}: {}", dir.display(), e);
            return None;
        }
        match Self::prepare_inner(rows, &dir) {
            Ok(a) => Some(a),
            Err(e) => {
                eprintln!("[killfeed] пропускаю киллфид: {}", e);
                let _ = std::fs::remove_dir_all(&dir);
                None
            }
        }
    }

    fn prepare_inner(rows: &[KillfeedRow], dir: &Path) -> Result<ArenaAssets, String> {
        let font = load_font()?;
        let icons = load_icons()?;
        let mut inputs: Vec<PathBuf> = Vec::with_capacity(rows.len());
        let mut prepared: Vec<PreparedRow> = Vec::with_capacity(rows.len());
        for (i, row) in rows.iter().enumerate() {
            let layout = layout_row(&font, row);
            let img = render_row_image(row, &layout, &font, &icons);
            let p = dir.join(format!("row_{:02}.png", i));
            write_png_rgba(&p, img.w as u32, img.h as u32, &img.px)?;
            inputs.push(p);
            prepared.push(PreparedRow {
                start: row.start,
                end: row.end,
                slot: row.slot,
                input_offset: i,
                row_w: layout.row_w,
            });
        }
        Ok(ArenaAssets { dir: dir.to_path_buf(), inputs, rows: prepared })
    }

    /// Один overlay на строку: PNG уже содержит капсулу, бейджи, иконки, текст и тень.
    pub fn filter_chain(&self, start_label: &str, first_input_index: usize, out_prefix: &str) -> (Vec<String>, String) {
        let mut chain: Vec<String> = Vec::new();
        let mut cur = start_label.to_string();
        for (n, row) in self.rows.iter().enumerate() {
            let row_x = 1920.0 - MARGIN_R - row.row_w;
            let row_y = MARGIN_T as f64 + row.slot as f64 * (ROW_H as f64 + ROW_GAP as f64);
            let en = format!(":enable='between(t,{:.3},{:.3})'", row.start, row.end);
            let base = first_input_index + row.input_offset;
            let out = format!("[{}n{}]", out_prefix, n);
            chain.push(format!(
                "{}[{}:v:0]overlay=x={:.0}:y={:.0}{}{}",
                cur,
                base,
                row_x - SHADOW_PAD,
                row_y - SHADOW_PAD as f64,
                en,
                out
            ));
            cur = out;
        }
        (chain, cur)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row_with(killer_level: Option<i64>, victim_level: Option<i64>, tags: &[&str]) -> KillfeedRow {
        KillfeedRow {
            start: 0.5,
            end: 5.7,
            slot: 0,
            killer_name: "ka1awist".into(),
            killer_level,
            victim_name: "Twilexxx".into(),
            victim_level,
            weapon: "AK-47".into(),
            tags: tags.iter().map(|s| s.to_string()).collect(),
        }
    }

    #[test]
    fn assets_font_and_icons_load() {
        let font = load_font().expect("font");
        let icons = load_icons().expect("icons");
        for name in ["hs", "smoke", "wb", "ns"] {
            let im = icons.get(name).expect("icon");
            assert_eq!((im.w, im.h), (36, 36), "icon {}", name);
            assert!(im.px.chunks(4).any(|p| p[3] > 200), "icon {} has no opaque pixels", name);
        }
        assert!(text_width(&font, "ka1awist", NAME_SIZE, NAME_TRACKING) > 60.0);
        assert_eq!(text_width(&font, "", NAME_SIZE, NAME_TRACKING), 0.0);
    }

    /// Главная проверка ровности: белые чернила каждой цифры/«?» должны быть точно по центру бейджа.
    #[test]
    fn arena_badge_digits_are_centered() {
        let font = load_font().expect("font");
        let icons = load_icons().expect("icons");
        let levels: Vec<Option<i64>> = (1..=10).map(Some).chain(std::iter::once(None)).collect();
        for lvl in levels {
            let row = row_with(lvl, Some(8), &["HS", "SMOKE"]);
            let layout = layout_row(&font, &row);
            let img = render_row_image(&row, &layout, &font, &icons);
            let pad = SHADOW_PAD as usize;
            let w = img.w;
            let bx = layout.killer_badge_x;
            let by = (ROW_H - BADGE) / 2.0; // 11
            // внутренняя область бейджа (без рамки и верхнего блика)
            let ix0 = (bx + 5.0).floor() as usize + pad;
            let ix1 = (bx + BADGE - 5.0).ceil() as usize + pad;
            let iy0 = (by + 5.0).floor() as usize + pad;
            let iy1 = (by + BADGE - 5.0).ceil() as usize + pad;
            let mut sum_w = 0.0f64;
            let mut min_x = f64::MAX;
            let mut max_x = f64::MIN;
            let mut min_y = f64::MAX;
            let mut max_y = f64::MIN;
            for y in iy0..iy1 {
                for x in ix0..ix1 {
                    let i = (y * w + x) * 4;
                    // фон бейджа тёмный; белые чернила цифры имеют min(r,g,b) > 190
                    let lum = img.px[i].min(img.px[i + 1]).min(img.px[i + 2]) as f64;
                    let wgt = ((lum - 190.0) / 65.0).clamp(0.0, 1.0);
                    if wgt > 0.05 {
                        let px = x as f64 + 0.5;
                        let py = y as f64 + 0.5;
                        sum_w += wgt;
                        min_x = min_x.min(px);
                        max_x = max_x.max(px);
                        min_y = min_y.min(py);
                        max_y = max_y.max(py);
                    }
                }
            }
            assert!(sum_w > 4.0, "level {:?}: цифра не найдена (sum_w={})", lvl, sum_w);
            let target_x = bx as f64 + BADGE as f64 / 2.0;
            let target_y = by as f64 + BADGE as f64 / 2.0;
            // поля слева/справа и сверху/снизу почти одинаковые (не «съехавшая» цифра)
            let left = min_x - (bx as f64 + pad as f64);
            let right = (bx as f64 + pad as f64 + BADGE as f64) - max_x;
            let top = min_y - (by as f64 + pad as f64);
            let bottom = (by as f64 + pad as f64 + BADGE as f64) - max_y;
            let bbox_cx = (min_x + max_x) / 2.0 - pad as f64;
            let bbox_cy = (min_y + max_y) / 2.0 - pad as f64;
            assert!(
                (bbox_cx - target_x).abs() <= 0.85,
                "level {:?}: bbox-центр цифры по X {:.2} vs {:.2}",
                lvl, bbox_cx, target_x
            );
            assert!(
                (bbox_cy - target_y).abs() <= 0.85,
                "level {:?}: bbox-центр цифры по Y {:.2} vs {:.2}",
                lvl, bbox_cy, target_y
            );
            assert!(
                (left - right).abs() <= 1.1,
                "level {:?}: поля слева/справа {:.2}/{:.2}",
                lvl, left, right
            );
            assert!(
                (top - bottom).abs() <= 1.1,
                "level {:?}: поля сверху/снизу {:.2}/{:.2}",
                lvl, top, bottom
            );
        }
    }

    #[test]
    fn arena_row_layout_and_png_are_valid() {
        let font = load_font().expect("font");
        let plain = row_with(Some(10), Some(7), &[]);
        let with_mods = row_with(Some(10), Some(7), &["HS", "SMOKE", "WB"]);
        let lp = layout_row(&font, &plain);
        let lm = layout_row(&font, &with_mods);
        assert!(lm.row_w > lp.row_w + 80.0, "mods must widen the row");
        assert!(lp.killer_badge_x < lp.killer_x && lp.killer_x < lp.chip_x && lp.chip_x < lp.victim_badge_x);
        assert!(lp.chip_w > 40.0, "weapon chip too narrow: {}", lp.chip_w);
        // без модификаторов между чипом и точкой нет лишнего пустого блока
        assert!(lp.dot_cx > lp.chip_x + lp.chip_w && lp.dot_cx < lm.dot_cx);

        let assets = ArenaAssets::prepare(&[plain, with_mods], &std::env::temp_dir().join(format!("hltc_arena_test_{}", std::process::id())));
        let assets = assets.expect("assets");
        assert_eq!(assets.inputs.len(), 2);
        for p in &assets.inputs {
            let bytes = std::fs::read(p).expect("png");
            let img = decode_png_rgba(&bytes).expect("row png decodes");
            assert_eq!(img.h, (ROW_H as usize) + 2 * SHADOW_PAD as usize);
            assert!(img.w > 180 + 2 * SHADOW_PAD as usize);
            // строка полупрозрачная (стекло), но с непрозрачными чернилами/бейджами
            assert!(img.px.chunks(4).any(|px| px[3] > 250));
            assert!(img.px.chunks(4).any(|px| px[3] > 30 && px[3] < 230));
        }
        let (chain, last) = assets.filter_chain("[vbase0]", 3, "kf");
        assert_eq!(chain.len(), 2);
        assert!(chain[0].starts_with("[vbase0][3:v:0]overlay=") && chain[0].contains("enable='between(t,0.500,5.700)'"));
        assert!(chain[1].contains("[kfn0][4:v:0]overlay=") && last == "[kfn1]");
        let _ = std::fs::remove_dir_all(&assets.dir);
    }

    /// Ручной предпросмотр: HLTC_ARENA_DUMP=<папка> cargo test --lib arena_preview_dump -- --nocapture
    /// Кладёт row_00.png…row_02.png (3 строки как в демо) и filter.txt для overlay на кадр.
    #[test]
    fn arena_preview_dump() {
        let Ok(dir) = std::env::var("HLTC_ARENA_DUMP") else {
            return;
        };
        let dir = PathBuf::from(dir);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("preview dir");
        let rows = vec![
            KillfeedRow {
                start: 0.0,
                end: 10.0,
                slot: 0,
                killer_name: "antkvasens".into(),
                killer_level: Some(10),
                victim_name: "Citif".into(),
                victim_level: Some(7),
                weapon: "AK-47".into(),
                tags: vec!["HS".into(), "SMOKE".into()],
            },
            KillfeedRow {
                start: 0.0,
                end: 10.0,
                slot: 1,
                killer_name: "ka1awist".into(),
                killer_level: Some(10),
                victim_name: "Twilexxx".into(),
                victim_level: Some(8),
                weapon: "AWP".into(),
                tags: vec!["NS".into()],
            },
            KillfeedRow {
                start: 0.0,
                end: 10.0,
                slot: 2,
                killer_name: "woIf".into(),
                killer_level: Some(9),
                victim_name: "-LeMaZ-".into(),
                victim_level: Some(10),
                weapon: "M4A1-S".into(),
                tags: vec!["HS".into()],
            },
        ];
        let assets = ArenaAssets::prepare(&rows, &dir).expect("assets");
        for (i, p) in assets.inputs.iter().enumerate() {
            std::fs::copy(p, dir.join(format!("row_{:02}.png", i))).expect("copy row");
        }
        // filter под входы: 0 = фон, 1..3 = row_00..row_02 (папка ассетов не нужна для копий)
        let mut chain = Vec::new();
        let mut cur = "[0:v]".to_string();
        for (i, r) in assets.rows.iter().enumerate() {
            let row_x = 1920.0 - MARGIN_R - r.row_w;
            let row_y = MARGIN_T as f64 + r.slot as f64 * (ROW_H as f64 + ROW_GAP as f64);
            let out = format!("[p{}]", i);
            chain.push(format!(
                "{}[{}:v]overlay=x={:.0}:y={:.0}:enable='between(t,0,10)'{}",
                cur,
                i + 1,
                row_x - SHADOW_PAD,
                row_y - SHADOW_PAD as f64,
                out
            ));
            cur = out;
        }
        chain.push(format!("{}null[outv]", cur));
        std::fs::write(dir.join("filter.txt"), chain.join(";")).expect("filter");
        let _ = std::fs::remove_dir_all(&assets.dir);
    }
}
