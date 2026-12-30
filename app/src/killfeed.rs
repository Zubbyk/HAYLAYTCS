//! Кастомный киллфид для клипов: плашка с ником и уровнем FACEIT убийцы и жертвы,
//! оружием и HS-тегом. Рендерится в финальном ffmpeg-проходе (encode_clip / compose_pov_sequence),
//! штатный киллфид CS2 на время записи скрывается через HLAE (pov/duel не страдают).
//!
//! Палитра уровней FACEIT здесь и в UI (`LVL_COLORS` в app.js) должна совпадать:
//! 7 — оранжевый, 8 — синий, 9 — фиолетовый, 10 — красный (чтобы 7–8 не выглядели как 10).

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::model::{Highlight, Kill, Player};

/// Ответ FACEIT-воркера (лишние поля avatar/ok/player_id игнорируются).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct FaceitEntry {
    #[serde(default)]
    pub level: Option<f64>,
    #[serde(default)]
    pub elo: Option<f64>,
    #[serde(default)]
    pub nickname: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
}

/// Контекст рендера киллфида на один джоб.
#[derive(Clone, Debug, Default)]
pub struct KillfeedCtx {
    pub enabled: bool,
    pub faceit: HashMap<String, FaceitEntry>,
    pub players: Vec<Player>,
}

impl KillfeedCtx {
    pub fn new(enabled: bool, faceit: HashMap<String, FaceitEntry>, players: Vec<Player>) -> Self {
        Self { enabled, faceit, players }
    }
}

/// Сколько секунд показывается строка киллфида (как в CS2).
pub const KILLFEED_LIFE: f64 = 5.2;
/// Максимум одновременно видимых строк (ACE = 5 килов).
pub const KILLFEED_SLOTS: usize = 5;

// Плашка тянется по содержимому: ширина строки считается по длине ников и оружия.
const ROW_H: f32 = 56.0;
const ROW_GAP: f32 = 8.0;
const MARGIN_R: f32 = 24.0;
const MARGIN_T: f32 = 24.0;
/// Все значки в киллфиде (уровни и модификаторы) — одного размера 36×36.
const BADGE: u32 = 36;
const PAD_X: f32 = 12.0;
const BADGE_GAP: f32 = 8.0;
const SECTION_GAP: f32 = 12.0;
const ICON_SIZE: f32 = 36.0;
const ICON_GAP: f32 = 4.0;
const WEAPON_ICON_GAP: f32 = 6.0;
const BADGE_Y: f32 = (ROW_H - BADGE as f32) / 2.0; // 10 px от верха строки
const NAME_SIZE: u32 = 24;
const WEAPON_SIZE: u32 = 18;
/// Цифры уровней — узкий жирный шрифт (Arial Narrow Bold), как на официальных значках FACEIT:
/// «10» помещается в кольцо с запасом по бокам даже после уменьшения в 2 POV.
const LEVEL_SIZE: u32 = 20;
/// Иконки-модификаторы кила в стиле CS2 (белые в игре, здесь коралловые), PNG 36×36.
const ICON_HS: &[u8] = include_bytes!("../assets/killfeed/hs.png");
const ICON_SMOKE: &[u8] = include_bytes!("../assets/killfeed/smoke.png");
const ICON_WB: &[u8] = include_bytes!("../assets/killfeed/wb.png");
const ICON_NS: &[u8] = include_bytes!("../assets/killfeed/ns.png");

/// Официальная палитра значков FACEIT (как на faceit.com):
/// 1 — серый, 2–3 — зелёный, 4–7 — жёлтый, 8–9 — оранжевый, 10 — красный.
/// `None` — нейтральный серый значок «?» (нет FACEIT-профиля).
pub fn level_rgb(level: Option<i64>) -> [u8; 3] {
    match level {
        Some(1) => [0xDD, 0xDD, 0xDD],
        Some(2) | Some(3) => [0x47, 0xE3, 0x6E],
        Some(4) | Some(5) | Some(6) | Some(7) => [0xFF, 0xCD, 0x25],
        Some(8) | Some(9) => [0xFF, 0x6C, 0x20],
        Some(10) => [0xE8, 0x01, 0x28],
        _ => [0x8A, 0x94, 0xA0],
    }
}

/// Длина цветной дуги на кольце значка FACEIT (в градусах, как прогресс внутри уровня).
fn level_arc_span(level: Option<i64>) -> f32 {
    match level {
        Some(1) => 16.0,
        Some(2) => 28.0,
        Some(3) => 48.0,
        Some(4) => 90.0,
        Some(5) => 136.0,
        Some(6) => 170.0,
        Some(7) => 192.0,
        Some(8) => 226.0,
        Some(9) => 244.0,
        Some(10) => 360.0,
        _ => 0.0,
    }
}

/// Кэш FACEIT-профилей (steamid → уровень/ник) в папке настроек.
pub fn cache_path() -> PathBuf {
    crate::paths::config_dir().join("faceit_cache.json")
}

pub fn read_faceit_cache() -> HashMap<String, FaceitEntry> {
    std::fs::read_to_string(cache_path())
        .ok()
        .and_then(|t| serde_json::from_str::<HashMap<String, FaceitEntry>>(&t).ok())
        .unwrap_or_default()
}

pub fn merge_faceit_cache(entries: &HashMap<String, FaceitEntry>) -> Result<(), String> {
    let mut cur = read_faceit_cache();
    for (sid, e) in entries {
        if sid.len() >= 10 {
            cur.insert(sid.clone(), e.clone());
        }
    }
    let dir = crate::paths::config_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("Не создать {}: {}", dir.display(), e))?;
    std::fs::write(cache_path(), serde_json::to_string_pretty(&cur).unwrap_or_default())
        .map_err(|e| format!("Не записать кэш FACEIT: {}", e))
}

fn level_for_sid(ctx: &KillfeedCtx, sid: &str) -> Option<i64> {
    if sid.is_empty() {
        return None;
    }
    let e = ctx.faceit.get(sid)?;
    if e.source.as_deref() == Some("steam") {
        return None;
    }
    e.level.and_then(|v| {
        if v.is_finite() && (1.0..=10.0).contains(&v) {
            Some(v.round() as i64)
        } else {
            None
        }
    })
}

fn resolve_victim_sid(k: &Kill, ctx: &KillfeedCtx) -> String {
    let sid = k.victim_steamid.trim();
    if !sid.is_empty() {
        return sid.to_string();
    }
    let name = k.victim.trim();
    ctx.players
        .iter()
        .find(|p| p.name.trim().eq_ignore_ascii_case(name))
        .map(|p| p.steamid.clone())
        .unwrap_or_default()
}

#[derive(Clone, Debug)]
pub struct KillfeedRow {
    pub start: f64,
    pub end: f64,
    pub slot: usize,
    pub killer_name: String,
    pub killer_level: Option<i64>,
    pub victim_name: String,
    pub victim_level: Option<i64>,
    pub weapon: String,
    pub tags: Vec<String>,
}

struct RawEvent {
    time: f64,
    killer_name: String,
    killer_sid: String,
    victim_name: String,
    victim_sid: String,
    weapon: String,
    tags: Vec<String>,
}

/// Иконки-модификаторы кила (как в киллфиде CS2): хедшот, дым, прострел, ноускоуп.
fn modifier_icons(tags: &[String]) -> Vec<&'static str> {
    let mut v: Vec<&'static str> = Vec::new();
    if tags.iter().any(|t| t.eq_ignore_ascii_case("HS")) {
        v.push("hs");
    }
    if tags.iter().any(|t| t.eq_ignore_ascii_case("SMOKE")) {
        v.push("smoke");
    }
    if tags.iter().any(|t| t.eq_ignore_ascii_case("WB")) {
        v.push("wb");
    }
    if tags.iter().any(|t| t.eq_ignore_ascii_case("NS")) {
        v.push("ns");
    }
    v.truncate(3);
    v
}

/// Построить строки киллфида для клипа: килы по времени клипа (с учётом jump-cut),
/// для смешной смерти — убийца → жертва POV. Слоты занимаются по очереди, как в CS2.
pub fn rows_for(h: &Highlight, ctx: &KillfeedCtx) -> Vec<KillfeedRow> {
    if !ctx.enabled {
        return Vec::new();
    }
    let mut evs: Vec<RawEvent> = Vec::new();
    let mut kills: Vec<&Kill> = h.kills.iter().collect();
    kills.sort_by_key(|k| k.tick);
    for k in kills {
        let Some(t) = crate::fx::clip_time_for_tick(h, k.tick) else { continue };
        evs.push(RawEvent {
            time: t,
            killer_name: h.player.clone(),
            killer_sid: h.steamid.clone(),
            victim_name: k.victim.clone(),
            victim_sid: resolve_victim_sid(k, ctx),
            weapon: k.weapon.clone(),
            tags: k.tags.clone(),
        });
    }
    if evs.is_empty() {
        if let Some(f) = &h.funny {
            if !f.attacker.trim().is_empty() {
                let tick = h.last_kill_tick.max(h.first_kill_tick);
                if let Some(t) = crate::fx::clip_time_for_tick(h, tick) {
                    evs.push(RawEvent {
                        time: t,
                        killer_name: f.attacker.clone(),
                        killer_sid: f.attacker_steamid.clone(),
                        victim_name: h.player.clone(),
                        victim_sid: h.steamid.clone(),
                        weapon: f.weapon.clone(),
                        tags: f.tags.clone(),
                    });
                }
            }
        }
    }
    evs.sort_by(|a, b| a.time.partial_cmp(&b.time).unwrap_or(std::cmp::Ordering::Equal));
    let mut free_at = [0.0f64; KILLFEED_SLOTS];
    let mut rows = Vec::new();
    for ev in evs {
        let start = (ev.time - 0.04).max(0.0);
        let mut slot = (0..KILLFEED_SLOTS).find(|&i| free_at[i] <= start + 0.02);
        if slot.is_none() {
            let mut best = 0usize;
            for i in 1..KILLFEED_SLOTS {
                if free_at[i] < free_at[best] {
                    best = i;
                }
            }
            slot = Some(best);
        }
        let slot = slot.unwrap();
        let end = start + KILLFEED_LIFE;
        free_at[slot] = end;
        rows.push(KillfeedRow {
            start,
            end,
            slot,
            killer_name: ev.killer_name,
            killer_level: level_for_sid(ctx, &ev.killer_sid),
            victim_name: ev.victim_name,
            victim_level: level_for_sid(ctx, &ev.victim_sid),
            weapon: ev.weapon,
            tags: ev.tags,
        });
    }
    rows
}

// --------------------------- PNG-ассеты (без внешних зависимостей) ---------------------------

fn png_chunk(out: &mut Vec<u8>, typ: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(typ);
    out.extend_from_slice(data);
    let mut crc = flate2::Crc::new();
    crc.update(typ);
    crc.update(data);
    out.extend_from_slice(&crc.sum().to_be_bytes());
}

fn write_png_rgba(path: &Path, w: u32, h: u32, pixels: &[u8]) -> Result<(), String> {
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

fn inside_round_rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> bool {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    let cx = if x < r { r } else if x > w - r { w - r } else { x };
    let cy = if y < r { r } else if y > h - r { h - r } else { y };
    let dx = x - cx;
    let dy = y - cy;
    dx * dx + dy * dy <= r * r + 1e-4
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Скруглённый прямоугольник с вертикальным градиентом, альфой и тонкой рамкой (антиалиасинг 3×3).
fn rounded_rect_png(
    path: &Path,
    w: u32,
    h: u32,
    radius: f32,
    top: [u8; 3],
    bottom: [u8; 3],
    alpha: f32,
    border: Option<([u8; 3], f32)>,
) -> Result<(), String> {
    let ss = 3u32;
    let total = (ss * ss) as f32;
    let mut px = vec![0u8; (w * h * 4) as usize];
    let (wf, hf) = (w as f32, h as f32);
    for y in 0..h {
        let grad_t = (y as f32 + 0.5) / hf;
        let fill = [
            lerp(top[0] as f32, bottom[0] as f32, grad_t),
            lerp(top[1] as f32, bottom[1] as f32, grad_t),
            lerp(top[2] as f32, bottom[2] as f32, grad_t),
        ];
        for x in 0..w {
            let mut covered = 0u32;
            let mut sum = [0.0f32; 3];
            let mut border_cov = 0u32;
            for sy in 0..ss {
                for sx in 0..ss {
                    let fx = x as f32 + (sx as f32 + 0.5) / ss as f32;
                    let fy = y as f32 + (sy as f32 + 0.5) / ss as f32;
                    if inside_round_rect(fx, fy, wf, hf, radius) {
                        covered += 1;
                        let inner = inside_round_rect(fx, fy, wf, hf, radius)
                            && !(fx < 1.15 || fy < 1.15 || fx > wf - 1.15 || fy > hf - 1.15);
                        if let Some((bc, _)) = border {
                            if !inner {
                                border_cov += 1;
                                sum[0] += bc[0] as f32;
                                sum[1] += bc[1] as f32;
                                sum[2] += bc[2] as f32;
                                continue;
                            }
                        }
                        sum[0] += fill[0];
                        sum[1] += fill[1];
                        sum[2] += fill[2];
                    }
                }
            }
            let idx = ((y * w + x) * 4) as usize;
            if covered > 0 {
                let c = covered as f32;
                let mut a = alpha;
                if let Some((_, ba)) = border {
                    let edge = border_cov as f32 / c;
                    a = alpha * (1.0 - edge) + ba * edge;
                }
                px[idx] = (sum[0] / c).clamp(0.0, 255.0) as u8;
                px[idx + 1] = (sum[1] / c).clamp(0.0, 255.0) as u8;
                px[idx + 2] = (sum[2] / c).clamp(0.0, 255.0) as u8;
                px[idx + 3] = ((covered as f32 / total) * a * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    write_png_rgba(path, w, h, &px)
}

/// Значок уровня FACEIT: тёмный круг (#121212), кольцо-трек (#1f1f1f),
/// цветная дуга прогресса и цифра цвета дуги внутри. Рисуется вектором с 4× сглаживанием.
fn badge_png(path: &Path, level: Option<i64>) -> Result<(), String> {
    let size = BADGE;
    let ss = 4u32;
    let total = (ss * ss) as f32;
    let w = size;
    let h = size;
    let cx = w as f32 / 2.0;
    let cy = h as f32 / 2.0;
    let disc_r = w as f32 / 2.0 - 0.5;
    let ring_r = disc_r * 0.815;
    let half_th = disc_r * 0.068;
    let base = level_rgb(level);
    let span = level_arc_span(level);
    let start = 222.0f32; // нижняя-левая точка, как в официальных значках FACEIT
    let mut px = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let mut acc = [0.0f32; 3];
            let mut cov = 0u32;
            for sy in 0..ss {
                for sx in 0..ss {
                    let fx = x as f32 + (sx as f32 + 0.5) / ss as f32;
                    let fy = y as f32 + (sy as f32 + 0.5) / ss as f32;
                    let dx = fx - cx;
                    let dy = fy - cy;
                    let r = (dx * dx + dy * dy).sqrt();
                    if r > disc_r {
                        continue;
                    }
                    let mut col = [0x12u8, 0x12, 0x12];
                    if (r - ring_r).abs() <= half_th {
                        let ang = (dx.atan2(-dy).to_degrees() + 360.0) % 360.0;
                        let rel = (ang - start + 360.0) % 360.0;
                        let in_arc = span >= 359.9 || (span > 0.0 && rel <= span);
                        col = if in_arc { base } else { [0x1F, 0x1F, 0x1F] };
                    }
                    acc[0] += col[0] as f32;
                    acc[1] += col[1] as f32;
                    acc[2] += col[2] as f32;
                    cov += 1;
                }
            }
            if cov > 0 {
                let idx = ((y * w + x) * 4) as usize;
                let c = cov as f32;
                px[idx] = (acc[0] / c).round() as u8;
                px[idx + 1] = (acc[1] / c).round() as u8;
                px[idx + 2] = (acc[2] / c).round() as u8;
                px[idx + 3] = ((cov as f32 / total) * 255.0).round() as u8;
            }
        }
    }
    write_png_rgba(path, w, h, &px)
}

fn bar_png(path: &Path, width: u32) -> Result<(), String> {
    rounded_rect_png(
        path,
        width,
        ROW_H as u32,
        12.0,
        [0x17, 0x1D, 0x27],
        [0x0B, 0x0E, 0x13],
        0.88,
        Some(([0x9A, 0xA5, 0xB1], 0.16)),
    )
}

fn copy_font(dir: &Path) -> bool {
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".to_string());
    let fonts = Path::new(&windir).join("Fonts");
    let mut bold_ok = false;
    for name in ["segoeuib.ttf", "arialbd.ttf", "arial.ttf"] {
        let p = fonts.join(name);
        if p.exists() && std::fs::copy(&p, dir.join("fontbold.ttf")).is_ok() {
            bold_ok = true;
            break;
        }
    }
    let mut num_ok = false;
    for name in ["ARIALNB.TTF", "arialnb.ttf", "bahnschrift.ttf", "segoeuib.ttf"] {
        let p = fonts.join(name);
        if p.exists() && std::fs::copy(&p, dir.join("fontnum.ttf")).is_ok() {
            num_ok = true;
            break;
        }
    }
    bold_ok && num_ok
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

/// Точная ширина текста Segoe UI Bold через GDI (тот же шрифт, что рисует ffmpeg);
/// если GDI недоступен — приблизительная оценка. Округляем вверх + 1 px запаса.
fn measure_text_width(text: &str, size_px: u32) -> f32 {
    if let Some(w) = gdi_text_width(text, size_px) {
        return w.ceil() + 1.0;
    }
    estimate_text_width(text, size_px as f32).ceil() + 1.0
}

#[cfg(windows)]
fn gdi_text_width(text: &str, size_px: u32) -> Option<f32> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::SIZE;
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, CreateFontW, DeleteDC, DeleteObject, GetTextExtentPoint32W, SelectObject,
        CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, FF_DONTCARE, FW_BOLD,
        HGDIOBJ, OUT_DEFAULT_PRECIS,
    };
    unsafe {
        let hdc = CreateCompatibleDC(None);
        if hdc.0.is_null() {
            return None;
        }
        let face: Vec<u16> = "Segoe UI\0".encode_utf16().collect();
        let hfont = CreateFontW(
            -(size_px as i32),
            0,
            0,
            0,
            FW_BOLD.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            (DEFAULT_PITCH.0 as u32) | (FF_DONTCARE.0 as u32),
            PCWSTR(face.as_ptr()),
        );
        if hfont.0.is_null() {
            let _ = DeleteDC(hdc);
            return None;
        }
        let old = SelectObject(hdc, HGDIOBJ(hfont.0));
        let wide: Vec<u16> = text.encode_utf16().collect();
        let mut sz = SIZE::default();
        let ok = GetTextExtentPoint32W(hdc, &wide, &mut sz).as_bool();
        SelectObject(hdc, old);
        let _ = DeleteObject(HGDIOBJ(hfont.0));
        let _ = DeleteDC(hdc);
        if ok {
            Some(sz.cx as f32)
        } else {
            None
        }
    }
}

#[cfg(not(windows))]
fn gdi_text_width(_text: &str, _size_px: u32) -> Option<f32> {
    None
}

/// Приблизительная ширина текста Segoe UI Bold для расчёта ширины плашки.
fn estimate_text_width(s: &str, size: f32) -> f32 {
    let mut w = 0.0f32;
    for ch in s.chars() {
        let factor = if ch == ' ' {
            0.30
        } else if ch.is_ascii_uppercase() || ch.is_ascii_digit() {
            0.64
        } else if ch.is_ascii_lowercase() {
            0.55
        } else if ch.is_ascii_punctuation() {
            0.42
        } else if ch.is_alphabetic() {
            0.60
        } else {
            0.55
        };
        w += factor * size;
    }
    w
}

struct PreparedRow {
    start: f64,
    end: f64,
    slot: usize,
    input_offset: usize,
    row_w: f32,
    killer_badge_x: f32,
    killer_x: f32,
    weapon_x: f32,
    icons_x: f32,
    victim_badge_x: f32,
    victim_x: f32,
    icon_count: usize,
    killer_file: String,
    killer_size: u32,
    victim_file: String,
    victim_size: u32,
    weapon_file: String,
    weapon_size: u32,
    num_k_file: String,
    num_v_file: String,
    num_k_size: u32,
    num_v_size: u32,
    num_k_color: String,
    num_v_color: String,
}

/// Готовые PNG/тексты для наложения киллфида (во временной папке `_kf_*`, чистится после кодирования).
pub struct KillfeedAssets {
    pub dir: PathBuf,
    /// PNG-входы по строкам: [свой фон строки, badge убийцы, badge жертвы, иконки-модификаторы…].
    pub inputs: Vec<PathBuf>,
    rows: Vec<PreparedRow>,
}

fn unique_id() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    format!("{:x}{:x}", nanos as u64, std::process::id())
}

impl KillfeedAssets {
    pub fn prepare(rows: &[KillfeedRow], base_dir: &Path) -> Option<KillfeedAssets> {
        if rows.is_empty() {
            return None;
        }
        let dir = base_dir.join(format!("_kf_{}", unique_id()));
        let _ = std::fs::remove_dir_all(&dir);
        if let Err(e) = std::fs::create_dir_all(&dir) {
            eprintln!("[killfeed] не создать {}: {}", dir.display(), e);
            return None;
        }
        let res = Self::prepare_inner(rows, &dir);
        match res {
            Ok(a) => Some(a),
            Err(e) => {
                eprintln!("[killfeed] пропускаю киллфид: {}", e);
                let _ = std::fs::remove_dir_all(&dir);
                None
            }
        }
    }

    fn prepare_inner(rows: &[KillfeedRow], dir: &Path) -> Result<KillfeedAssets, String> {
        if !copy_font(dir) {
            return Err("не найден шрифт для киллфида".into());
        }
        let write_txt = |name: &str, content: &str| -> Result<String, String> {
            std::fs::write(dir.join(name), content).map_err(|e| format!("Не записать {}: {}", name, e))?;
            Ok(name.to_string())
        };
        let icon_sources: [(&str, &[u8]); 4] = [("hs", ICON_HS), ("smoke", ICON_SMOKE), ("wb", ICON_WB), ("ns", ICON_NS)];
        let mut icon_paths: HashMap<&'static str, PathBuf> = HashMap::new();
        for (name, bytes) in icon_sources {
            let p = dir.join(format!("icon_{}.png", name));
            std::fs::write(&p, bytes).map_err(|e| format!("Не записать {}: {}", p.display(), e))?;
            icon_paths.insert(name, p);
        }
        let mut badge_files: HashMap<Option<i64>, PathBuf> = HashMap::new();
        let mut inputs: Vec<PathBuf> = Vec::new();
        let mut prepared: Vec<PreparedRow> = Vec::new();
        for (i, row) in rows.iter().enumerate() {
            let k_badge = if let Some(p) = badge_files.get(&row.killer_level) {
                p.clone()
            } else {
                let p = dir.join(format!("badge_k{:02}.png", i));
                badge_png(&p, row.killer_level)?;
                badge_files.insert(row.killer_level, p.clone());
                p
            };
            let v_badge = if let Some(p) = badge_files.get(&row.victim_level) {
                p.clone()
            } else {
                let p = dir.join(format!("badge_v{:02}.png", i));
                badge_png(&p, row.victim_level)?;
                badge_files.insert(row.victim_level, p.clone());
                p
            };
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
            let killer_size = NAME_SIZE;
            let victim_size = NAME_SIZE;
            let weapon_size = WEAPON_SIZE;
            let icons = modifier_icons(&row.tags);
            let icon_count = icons.len();
            // единые размеры текста + точные ширины по шрифту: одинаковые отступы во всех строках
            let killer_w = measure_text_width(&killer, killer_size);
            let victim_w = measure_text_width(&victim, victim_size);
            let weapon_w = measure_text_width(&weapon, weapon_size);
            let icons_w = if icon_count > 0 {
                WEAPON_ICON_GAP + icon_count as f32 * ICON_SIZE + (icon_count as f32 - 1.0) * ICON_GAP
            } else {
                0.0
            };
            let mut x = PAD_X;
            let killer_badge_x = x;
            x += BADGE as f32 + BADGE_GAP;
            let killer_x = x;
            x += killer_w + SECTION_GAP;
            let weapon_x = x;
            x += weapon_w + icons_w + SECTION_GAP;
            let icons_x = weapon_x + weapon_w + WEAPON_ICON_GAP;
            let victim_badge_x = x;
            x += BADGE as f32 + BADGE_GAP;
            let victim_x = x;
            x += victim_w + PAD_X;
            let row_w = x.ceil().max(210.0);
            let bar = dir.join(format!("bar_{}.png", i));
            bar_png(&bar, row_w as u32)?;
            let input_offset = inputs.len();
            inputs.push(bar);
            inputs.push(k_badge);
            inputs.push(v_badge);
            for name in &icons {
                if let Some(p) = icon_paths.get(name) {
                    inputs.push(p.clone());
                }
            }
            let num_k = row.killer_level.map(|n| n.to_string()).unwrap_or_else(|| "?".to_string());
            let num_v = row.victim_level.map(|n| n.to_string()).unwrap_or_else(|| "?".to_string());
            // одинаковая цифра для всех уровней (и 7, и 10) — одинаковый размер и центрирование
            let num_k_size = LEVEL_SIZE;
            let num_v_size = LEVEL_SIZE;
            let hex_of = |lvl: Option<i64>| -> String {
                let c = level_rgb(lvl);
                format!("0x{:02X}{:02X}{:02X}", c[0], c[1], c[2])
            };
            prepared.push(PreparedRow {
                start: row.start,
                end: row.end,
                slot: row.slot,
                input_offset,
                row_w,
                killer_badge_x,
                killer_x,
                weapon_x,
                icons_x,
                victim_badge_x,
                victim_x,
                icon_count,
                killer_file: write_txt(&format!("k{}.txt", i), &killer)?,
                killer_size,
                victim_file: write_txt(&format!("v{}.txt", i), &victim)?,
                victim_size,
                weapon_file: write_txt(&format!("w{}.txt", i), &weapon)?,
                weapon_size,
                num_k_file: write_txt(&format!("nk{}.txt", i), &num_k)?,
                num_v_file: write_txt(&format!("nv{}.txt", i), &num_v)?,
                num_k_size,
                num_v_size,
                num_k_color: hex_of(row.killer_level),
                num_v_color: hex_of(row.victim_level),
            });
        }
        Ok(KillfeedAssets { dir: dir.to_path_buf(), inputs, rows: prepared })
    }

    /// Цепочка фильтров: overlay PNG-плашек и drawtext поверх `start_label`.
    /// `first_input_index` — индекс первого PNG-входа в команде ffmpeg (после всех остальных -i).
    pub fn filter_chain(&self, start_label: &str, first_input_index: usize, out_prefix: &str) -> (Vec<String>, String) {
        let mut chain: Vec<String> = Vec::new();
        let mut cur = start_label.to_string();
        let mut n = 0usize;
        for row in &self.rows {
            let row_x = 1920.0 - MARGIN_R - row.row_w;
            let row_y = MARGIN_T as f64 + row.slot as f64 * (ROW_H as f64 + ROW_GAP as f64);
            let en = format!(":enable='between(t,{:.3},{:.3})'", row.start, row.end);
            let base = first_input_index + row.input_offset;
            let push = |filter: String, cur: &mut String, chain: &mut Vec<String>, n: &mut usize| {
                let out = format!("[{}n{}]", out_prefix, *n);
                chain.push(format!("{}{}{}", cur, filter, out));
                *cur = out.clone();
                *n += 1;
            };
            // 1) фон строки + бейджи уровней + иконки-модификаторы: все 36×36, по центру строки
            push(
                format!("[{}:v:0]overlay=x={:.0}:y={:.0}{}", base, row_x, row_y, en),
                &mut cur,
                &mut chain,
                &mut n,
            );
            push(
                format!(
                    "[{}:v:0]overlay=x={:.0}:y={:.0}{}",
                    base + 1,
                    row_x + row.killer_badge_x,
                    row_y + BADGE_Y as f64,
                    en
                ),
                &mut cur,
                &mut chain,
                &mut n,
            );
            push(
                format!(
                    "[{}:v:0]overlay=x={:.0}:y={:.0}{}",
                    base + 2,
                    row_x + row.victim_badge_x,
                    row_y + BADGE_Y as f64,
                    en
                ),
                &mut cur,
                &mut chain,
                &mut n,
            );
            for j in 0..row.icon_count {
                let ix = row_x + row.icons_x + j as f32 * (ICON_SIZE + ICON_GAP);
                let iy = row_y + BADGE_Y as f64;
                push(
                    format!("[{}:v:0]overlay=x={:.0}:y={:.0}{}", base + 3 + j, ix, iy, en),
                    &mut cur,
                    &mut chain,
                    &mut n,
                );
            }
            // 2) текст: единые размеры и выравнивание по базовой линии (y_align=baseline).
            //    Имена (24px): baseline = row_y+37 → визуальный центр строки 56px.
            //    Оружие (18px): baseline = row_y+34.5 → тот же центр.
            //    Цифры уровней (20px Arial Narrow Bold): baseline = row_y+35, тем же центром
            //    и с одинаковым размером для «7» и «10».
            let dt = |font: &str, file: &str, size: u32, color: &str, x: String, y: String| -> String {
                format!(
                    "drawtext=fontfile={}:textfile={}:expansion=none:fontsize={}:fontcolor={}:y_align=1:x={}:y={}{}",
                    font, file, size, color, x, y, en
                )
            };
            push(
                dt(
                    "fontbold.ttf",
                    &row.killer_file,
                    row.killer_size,
                    "0xF2F5F8",
                    format!("{:.0}", row_x + row.killer_x),
                    format!("{:.1}", row_y + 37.0),
                ),
                &mut cur,
                &mut chain,
                &mut n,
            );
            push(
                dt(
                    "fontbold.ttf",
                    &row.weapon_file,
                    row.weapon_size,
                    "0xC9FF2F",
                    format!("{:.0}", row_x + row.weapon_x),
                    format!("{:.1}", row_y + 34.5),
                ),
                &mut cur,
                &mut chain,
                &mut n,
            );
            push(
                dt(
                    "fontbold.ttf",
                    &row.victim_file,
                    row.victim_size,
                    "0xF2F5F8",
                    format!("{:.0}", row_x + row.victim_x),
                    format!("{:.1}", row_y + 37.0),
                ),
                &mut cur,
                &mut chain,
                &mut n,
            );
            push(
                dt(
                    "fontnum.ttf",
                    &row.num_k_file,
                    row.num_k_size,
                    &row.num_k_color,
                    format!("{:.0}+(36-text_w)/2", row_x + row.killer_badge_x),
                    format!("{:.1}", row_y + 35.0),
                ),
                &mut cur,
                &mut chain,
                &mut n,
            );
            push(
                dt(
                    "fontnum.ttf",
                    &row.num_v_file,
                    row.num_v_size,
                    &row.num_v_color,
                    format!("{:.0}+(36-text_w)/2", row_x + row.victim_badge_x),
                    format!("{:.1}", row_y + 35.0),
                ),
                &mut cur,
                &mut chain,
                &mut n,
            );
        }
        (chain, cur)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Funny, Kill};

    fn kill(tick: i64, victim: &str, victim_sid: &str, tags: &[&str]) -> Kill {
        Kill {
            tick,
            victim: victim.into(),
            victim_steamid: victim_sid.into(),
            weapon: "M4A4".into(),
            weapon_raw: "m4a4".into(),
            tags: tags.iter().map(|s| s.to_string()).collect(),
        }
    }

    fn hl(kind: &str, player: &str, sid: &str, kills: Vec<Kill>, segments: Vec<[i64; 2]>) -> Highlight {
        Highlight {
            id: "h1".into(),
            round: 17,
            player: player.into(),
            steamid: sid.into(),
            team: "T".into(),
            kind: kind.into(),
            category: "multi".into(),
            reasons: vec!["multi".into()],
            kills_count: kills.len() as i64,
            kills,
            tags: vec![],
            score: 90,
            segments: segments.clone(),
            start_tick: segments.first().map(|s| s[0]).unwrap_or(0),
            end_tick: segments.last().map(|s| s[1]).unwrap_or(0),
            first_kill_tick: 0,
            last_kill_tick: 0,
            round_end_tick: 0,
            round_winner: "CT".into(),
            clutch: 0,
            defuse_tick: 0,
            funny: None,
            start_clock: String::new(),
            end_clock: String::new(),
            duration: 28.2,
            cut_seconds: 29.3,
            rank: 0,
        }
    }

    #[test]
    fn killfeed_rows_times_slots_and_levels() {
        let mut faceit = HashMap::new();
        faceit.insert("1".to_string(), FaceitEntry { level: Some(10.0), source: Some("faceit".into()), ..Default::default() });
        faceit.insert("4".to_string(), FaceitEntry { level: Some(8.0), source: Some("faceit".into()), ..Default::default() });
        let ctx = KillfeedCtx::new(
            true,
            faceit,
            vec![
                Player { steamid: "1".into(), name: "ka1awist".into(), team: "T".into() },
                Player { steamid: "4".into(), name: "Twilexxx".into(), team: "CT".into() },
            ],
        );
        let h = hl(
            "4K",
            "ka1awist",
            "1",
            vec![
                kill(96789, "-LeMaZ-", "2", &[]),
                kill(98009, "p1ac3o", "3", &["HS"]),
                kill(98121, "FIZLGAMING", "5", &[]),
                kill(99926, "Twilexxx", "", &["HS"]),
            ],
            vec![[96469, 97045], [97689, 98377], [99606, 100150]],
        );
        let rows = rows_for(&h, &ctx);
        assert_eq!(rows.len(), 4);
        let times: Vec<f64> = rows.iter().map(|r| (r.start * 100.0).round() / 100.0).collect();
        assert_eq!(times, vec![4.96, 13.96, 15.71, 24.71]);
        assert_eq!(rows[0].slot, 0);
        assert_eq!(rows[1].slot, 0); // первая строка уже истекла
        assert_eq!(rows[2].slot, 1);
        assert_eq!(rows[3].slot, 0);
        assert_eq!(rows[0].killer_level, Some(10));
        assert_eq!(rows[0].victim_level, None);
        // жертва без victim_steamid ищется по нику в meta.players
        assert_eq!(rows[3].victim_level, Some(8));
        // официальная палитра FACEIT: 4–7 жёлтые, 8–9 оранжевые, 10 красный
        assert_eq!(level_rgb(Some(7)), [0xFF, 0xCD, 0x25]);
        assert_eq!(level_rgb(Some(8)), [0xFF, 0x6C, 0x20]);
        assert_ne!(level_rgb(Some(7)), level_rgb(Some(10)));
        assert_ne!(level_rgb(Some(8)), level_rgb(Some(10)));
        assert_eq!(level_rgb(Some(10)), [0xE8, 0x01, 0x28]);
        // выключенный киллфид ничего не строит
        let off = KillfeedCtx::new(false, HashMap::new(), vec![]);
        assert!(rows_for(&h, &off).is_empty());
    }

    #[test]
    fn killfeed_funny_uses_attacker_to_victim() {
        let mut faceit = HashMap::new();
        faceit.insert("5".to_string(), FaceitEntry { level: Some(7.0), source: Some("faceit".into()), ..Default::default() });
        faceit.insert("1".to_string(), FaceitEntry { level: Some(6.0), source: Some("faceit".into()), ..Default::default() });
        let ctx = KillfeedCtx::new(true, faceit, vec![]);
        let mut h = hl("FUNNY", "ka1awist", "1", vec![], vec![[100, 700]]);
        h.first_kill_tick = 200;
        h.last_kill_tick = 200;
        h.funny = Some(Funny {
            attacker: "attacker".into(),
            attacker_steamid: "5".into(),
            weapon: "HE Grenade".into(),
            weapon_raw: "hegrenade".into(),
            tags: vec!["GRENADE".into()],
        });
        let rows = rows_for(&h, &ctx);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].killer_name, "attacker");
        assert_eq!(rows[0].killer_level, Some(7));
        assert_eq!(rows[0].victim_name, "ka1awist");
        assert_eq!(rows[0].victim_level, Some(6));
    }
}
