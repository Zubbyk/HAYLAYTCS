//! Кастомный киллфид для клипов (стиль ARENA Glass): стеклянная капсула, бейджи уровней FACEIT
//! с запечёнными цифрами, ник и чип оружия шрифтом Onest Bold, кружки-модификаторы CS2.
//! Строки собираются в `killfeed_render` и накладываются ffmpeg в финальном проходе
//! (encode_clip / compose_pov_sequence); штатный киллфид CS2 на время записи скрывается через HLAE.
//!
//! Палитра уровней FACEIT здесь и в UI (`LVL_COLORS` в app.js) должна совпадать:
//! 1 — серый, 2–3 — зелёный, 4–7 — жёлтый, 8–9 — оранжевый, 10 — красный.

use std::collections::HashMap;
use std::path::PathBuf;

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
pub(crate) fn modifier_icons(tags: &[String]) -> Vec<&'static str> {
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

pub use crate::killfeed_render::ArenaAssets as KillfeedAssets;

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
