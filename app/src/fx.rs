//! Звуковые и визуальные эффекты на килах (только при включённом переключателе «Эффекты»).
//! Считаем моменты килов в таймлайне клипа (с учётом jump-cut склейки) и готовим:
//! - события вспышки (kill_fx) — полупрозрачный оверлей в ffmpeg на каждом убийстве;
//! - звуковые дорожки (sfx_cues): «Headshot!» на хедшотах, Double/Triple/Multi/Monster Kill на мультикилах.
//! Ассеты встроены в бинарник (include_bytes!) и при первом использовании кладутся в work/fx.

use std::path::PathBuf;

use crate::model::{Highlight, TICKRATE};
use crate::paths;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SfxKind {
    Headshot,
    DoubleKill,
    TripleKill,
    MultiKill,
    MonsterKill,
}

impl SfxKind {
    pub fn filename(self) -> &'static str {
        match self {
            SfxKind::Headshot => "headshot.ogg",
            SfxKind::DoubleKill => "doublekill.ogg",
            SfxKind::TripleKill => "triplekill.ogg",
            SfxKind::MultiKill => "multikill.ogg",
            SfxKind::MonsterKill => "monsterkill.ogg",
        }
    }

    pub fn bytes(self) -> &'static [u8] {
        match self {
            SfxKind::Headshot => include_bytes!("../assets/fx/headshot.ogg"),
            SfxKind::DoubleKill => include_bytes!("../assets/fx/doublekill.ogg"),
            SfxKind::TripleKill => include_bytes!("../assets/fx/triplekill.ogg"),
            SfxKind::MultiKill => include_bytes!("../assets/fx/multikill.ogg"),
            SfxKind::MonsterKill => include_bytes!("../assets/fx/monsterkill.ogg"),
        }
    }

    pub const ALL: [SfxKind; 5] = [SfxKind::Headshot, SfxKind::DoubleKill, SfxKind::TripleKill, SfxKind::MultiKill, SfxKind::MonsterKill];
}

#[derive(Clone, Debug)]
pub struct KillFx {
    pub time: f64,
    pub headshot: bool,
    /// 1-based номер кила в хайлайте (хронологически)
    pub index: usize,
}

#[derive(Clone, Debug)]
pub struct SfxCue {
    pub time: f64,
    pub kind: SfxKind,
}

/// Время тика в секундах от начала итогового клипа (сегменты идут встык, как в encode_clip).
pub fn clip_time_for_tick(h: &Highlight, tick: i64) -> Option<f64> {
    let segs: Vec<[i64; 2]> = if h.segments.is_empty() { vec![[h.start_tick, h.end_tick]] } else { h.segments.clone() };
    let mut acc = 0.0;
    for seg in segs {
        let s = seg[0].max(3);
        let e = seg[1].max(s + 64);
        if tick >= s && tick <= e {
            return Some(acc + (tick - s) as f64 / TICKRATE as f64);
        }
        acc += (e - s) as f64 / TICKRATE as f64;
    }
    None
}

/// Килы хайлайта в хронологическом порядке с временем в клипе.
pub fn kill_fx(h: &Highlight) -> Vec<KillFx> {
    let mut kills = h.kills.clone();
    kills.sort_by_key(|k| k.tick);
    let mut out = Vec::new();
    for (i, k) in kills.iter().enumerate() {
        let Some(time) = clip_time_for_tick(h, k.tick) else { continue };
        let headshot = k.tags.iter().any(|t| t.eq_ignore_ascii_case("HS"));
        out.push(KillFx { time, headshot, index: i + 1 });
    }
    out
}

/// Озвучка: на каждый хедшот — «Headshot!»; на 2/3/4/5-й кил — Double/Triple/Multi/Monster Kill.
/// Если кил одновременно хедшот и мультикил, сначала звучит «Headshot!», затем через 0.5 с — мультикил.
pub fn sfx_cues(h: &Highlight) -> Vec<SfxCue> {
    let ks = kill_fx(h);
    let mut cues = Vec::new();
    for k in &ks {
        if k.headshot {
            cues.push(SfxCue { time: k.time, kind: SfxKind::Headshot });
        }
        if k.index >= 2 && k.index <= 5 {
            let kind = match k.index {
                2 => SfxKind::DoubleKill,
                3 => SfxKind::TripleKill,
                4 => SfxKind::MultiKill,
                _ => SfxKind::MonsterKill,
            };
            let delay = if k.headshot { 0.50 } else { 0.04 };
            cues.push(SfxCue { time: k.time + delay, kind });
        }
    }
    cues
}

/// Записать встроенные OGG-ассеты в work/fx (если ещё не записаны) и вернуть папку.
pub fn ensure_assets() -> Result<PathBuf, String> {
    let dir = paths::work_dir().join("fx");
    std::fs::create_dir_all(&dir).map_err(|e| format!("Не создать {}: {}", dir.display(), e))?;
    for kind in SfxKind::ALL {
        let p = dir.join(kind.filename());
        let bytes = kind.bytes();
        let ok = std::fs::metadata(&p).map(|m| m.len() == bytes.len() as u64).unwrap_or(false);
        if !ok {
            std::fs::write(&p, bytes).map_err(|e| format!("Не записать {}: {}", p.display(), e))?;
        }
    }
    Ok(dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Funny, Kill};

    fn kill(tick: i64, victim: &str, tags: &[&str]) -> Kill {
        Kill {
            tick,
            victim: victim.into(),
            victim_steamid: String::new(),
            weapon: "M4A4".into(),
            weapon_raw: "m4a4".into(),
            tags: tags.iter().map(|s| s.to_string()).collect(),
        }
    }

    fn hl(kind: &str, kills: Vec<Kill>, segments: Vec<[i64; 2]>) -> Highlight {
        Highlight {
            id: "h1".into(),
            round: 17,
            player: "ka1awist".into(),
            steamid: "1".into(),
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
    fn r17_kill_times_and_voices() {
        // реальные тики/сегменты r17_ka1awist_4k: килы на 5.0, 14.0, 15.75, 24.75 с
        let h = hl(
            "4K",
            vec![
                kill(96789, "-LeMaZ-", &[]),
                kill(98009, "p1ac3o", &["HS"]),
                kill(98121, "FIZLGAMING", &[]),
                kill(99926, "Twilexxx", &["HS"]),
            ],
            vec![[96469, 97045], [97689, 98377], [99606, 100150]],
        );
        let ks = kill_fx(&h);
        let times: Vec<f64> = ks.iter().map(|k| (k.time * 100.0).round() / 100.0).collect();
        assert_eq!(times, vec![5.0, 14.0, 15.75, 24.75]);
        assert_eq!(ks.iter().map(|k| k.headshot).collect::<Vec<_>>(), vec![false, true, false, true]);
        let cues = sfx_cues(&h);
        let kinds: Vec<SfxKind> = cues.iter().map(|c| c.kind).collect();
        assert_eq!(
            kinds,
            vec![
                SfxKind::Headshot,    // 1-й кил? нет — 2-й (14.0) хедшот
                SfxKind::DoubleKill,  // 14.0 + 0.5
                SfxKind::TripleKill,  // 15.75 + 0.04
                SfxKind::Headshot,    // 24.75
                SfxKind::MultiKill,   // 24.75 + 0.5
            ]
        );
        // проверим, что DoubleKill идёт после Headshot, а TripleKill — после 2-го кила
        assert!((cues[1].time - 14.5).abs() < 1e-9);
        assert!((cues[2].time - 15.79).abs() < 1e-9);
        assert!((cues[4].time - 25.25).abs() < 1e-9);
    }

    #[test]
    fn ace_maps_to_monster_kill() {
        let segs = vec![[0, 2000]];
        let kills = vec![
            kill(100, "a", &["HS"]),
            kill(300, "b", &["HS"]),
            kill(500, "c", &["HS"]),
            kill(700, "d", &["HS"]),
            kill(900, "e", &["HS"]),
        ];
        let h = hl("ACE", kills, segs);
        let cues = sfx_cues(&h);
        let kinds: Vec<SfxKind> = cues.iter().map(|c| c.kind).collect();
        assert_eq!(
            kinds,
            vec![
                SfxKind::Headshot,
                SfxKind::Headshot,
                SfxKind::DoubleKill,
                SfxKind::Headshot,
                SfxKind::TripleKill,
                SfxKind::Headshot,
                SfxKind::MultiKill,
                SfxKind::Headshot,
                SfxKind::MonsterKill,
            ]
        );
    }

    #[test]
    fn single_opening_headshot_and_empty_cases() {
        // R02: один хедшот на 5.0 с
        let h = hl("OPENING", vec![kill(9103, "Twilexxx", &["HS"])], vec![[8783, 9327]]);
        let ks = kill_fx(&h);
        assert_eq!(ks.len(), 1);
        assert!((ks[0].time - 5.0).abs() < 1e-9);
        let cues = sfx_cues(&h);
        assert_eq!(cues.len(), 1);
        assert_eq!(cues[0].kind, SfxKind::Headshot);
        // без килов (фейковая смерть/дефьюз) — пусто
        let funny = hl("FUNNY", vec![], vec![[100, 700]]);
        assert!(kill_fx(&funny).is_empty() && sfx_cues(&funny).is_empty());
        let mut defuse = hl("DEFUSE", vec![], vec![[100, 700]]);
        defuse.funny = Some(Funny::default());
        assert!(sfx_cues(&defuse).is_empty());
    }
}
