use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Score {
    #[serde(rename = "CT")]
    pub ct: i64,
    #[serde(rename = "T")]
    pub t: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Player {
    pub steamid: String,
    pub name: String,
    pub team: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Rules {
    pub pre: f64,
    pub post: f64,
    pub cut_gap: f64,
    pub cut_after: f64,
    pub cut_before: f64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Meta {
    pub demo: String,
    pub map: String,
    pub server: String,
    pub tickrate: i64,
    pub rounds: i64,
    pub knife_round: bool,
    pub score: Score,
    pub total_kills: i64,
    pub rules: Rules,
    pub players: Vec<Player>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Kill {
    pub tick: i64,
    pub victim: String,
    /// SteamID жертвы (для уровня FACEIT в киллфиде; в старых сохранённых данных может отсутствовать).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub victim_steamid: String,
    pub weapon: String,
    pub weapon_raw: String,
    pub tags: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Funny {
    pub attacker: String,
    pub attacker_steamid: String,
    pub weapon: String,
    pub weapon_raw: String,
    pub tags: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Highlight {
    pub id: String,
    pub round: i64,
    pub player: String,
    pub steamid: String,
    pub team: String,
    pub kind: String,
    pub category: String,
    pub reasons: Vec<String>,
    pub kills_count: i64,
    pub kills: Vec<Kill>,
    pub tags: Vec<String>,
    pub score: i64,
    pub segments: Vec<[i64; 2]>,
    pub start_tick: i64,
    pub end_tick: i64,
    pub first_kill_tick: i64,
    pub last_kill_tick: i64,
    pub round_end_tick: i64,
    pub round_winner: String,
    pub clutch: i64,
    pub defuse_tick: i64,
    pub funny: Option<Funny>,
    pub start_clock: String,
    pub end_clock: String,
    pub duration: f64,
    pub cut_seconds: f64,
    #[serde(default)]
    pub rank: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Analysis {
    pub meta: Meta,
    pub highlights: Vec<Highlight>,
}

pub const TICKRATE: i64 = 64;
pub const PRE_TICKS: i64 = 5 * TICKRATE;
pub const POST_TICKS: i64 = (3.5 * TICKRATE as f64) as i64;
pub const CUT_GAP_TICKS: i64 = 10 * TICKRATE;
pub const CUT_AFTER_TICKS: i64 = 4 * TICKRATE;
pub const CUT_BEFORE_TICKS: i64 = 5 * TICKRATE;
pub const DEFUSE_PRE_TICKS: i64 = 9 * TICKRATE;
pub const ROUND_END_POST_TICKS: i64 = (2.5 * TICKRATE as f64) as i64;
pub const ROUND_END_INCLUDE_GAP: i64 = 6 * TICKRATE;
pub const MAX_TAIL_TICKS: i64 = 4 * TICKRATE;
pub const DEFUSE_ATTACH_TICKS: i64 = 12 * TICKRATE;

pub fn fmt_clock(tick: i64) -> String {
    let total = (((tick as f64) / TICKRATE as f64).round_ties_even() as i64).max(0);
    format!("{:02}:{:02}", total / 60, total % 60)
}

pub fn round1(x: f64) -> f64 {
    (x * 10.0).round_ties_even() / 10.0
}

pub fn slugify(name: &str, steamid: &str) -> String {
    let mut s: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .collect();
    if s.is_empty() {
        let tail: String = steamid.chars().rev().take(5).collect::<Vec<_>>().into_iter().rev().collect();
        s = format!("p{}", tail);
    }
    s.truncate(24);
    s
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ClipResult {
    pub id: String,
    pub rank: i64,
    pub player: String,
    pub round: i64,
    pub kind: String,
    pub file: Option<String>,
    pub duration: Option<f64>,
    pub expected_duration: f64,
    pub size_mb: f64,
    pub status: String,
    pub cut_seconds: f64,
    pub segments: i64,
    #[serde(default)]
    pub error: Option<String>,
    /// 2 POV: одиночные файлы для переключателя POV в просмотрщике (пути относительно папки матча).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pov1_file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pov2_file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pov2_player: Option<String>,
    /// Раскладка 2 POV-дуэли: `arena_glass` — E · Arena Glass (новые клипы); у старых отсутствует.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duel_layout: Option<String>,
    /// Секунда, с которой в 2 POV-дуэли показывается «УБИТ» (для оверлея при развороте POV 2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duel_dead_at: Option<f64>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct LibraryPlayer {
    pub steamid: String,
    pub name: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct LibraryMatch {
    pub slug: String,
    pub map: String,
    pub server: String,
    pub rounds: i64,
    pub score: Score,
    pub demo_name: String,
    pub added_at: String,
    pub players: Vec<LibraryPlayer>,
    pub clips: Vec<ClipResult>,
    pub clips_count: usize,
    pub total_mb: f64,
    pub highlights_total: usize,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Library {
    #[serde(default)]
    pub matches: std::collections::BTreeMap<String, LibraryMatch>,
}
