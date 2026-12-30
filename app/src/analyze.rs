use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use source2_demo::prelude::*;
use source2_demo::proto::{CMsgPlayerInfo, CSvcMsgServerInfo};

use crate::model::*;

const GRENADE_WORDS: &[&str] = &["hegrenade", "molotov", "incgrenade", "inferno", "flashbang", "smokegrenade", "decoy", "fraggrenade"];
const KIND_PRIORITY: &[&str] = &["multi", "clutch", "defuse", "knife", "grenade", "awp", "winning", "opening"];

fn weapon_label(weapon: &str) -> String {
    let w = weapon.to_lowercase();
    let mapped = match w.as_str() {
        "ak47" => "AK-47", "m4a1" => "M4A4", "m4a1_silencer" => "M4A1-S", "awp" => "AWP", "ssg08" => "SSG 08",
        "aug" => "AUG", "sg556" => "SG 553", "famas" => "FAMAS", "galilar" => "Galil AR", "glock" => "Glock-18",
        "usp_silencer" => "USP-S", "hkp2000" => "P2000", "p2000" => "P2000", "p250" => "P250",
        "deagle" => "Desert Eagle", "revolver" => "R8 Revolver", "fiveseven" => "Five-SeveN", "tec9" => "Tec-9",
        "cz75a" => "CZ75-Auto", "elite" => "Dual Berettas", "mac10" => "MAC-10", "mp9" => "MP9", "mp7" => "MP7",
        "mp5sd" => "MP5-SD", "ump45" => "UMP-45", "p90" => "P90", "bizon" => "PP-Bizon", "nova" => "Nova",
        "xm1014" => "XM1014", "sawedoff" => "Sawed-Off", "mag7" => "MAG-7", "m249" => "M249", "negev" => "Negev",
        "taser" => "Zeus x27", "hegrenade" => "HE Grenade", "molotov" => "Molotov", "incgrenade" => "Incendiary",
        "inferno" => "Molotov", "flashbang" => "Flashbang", "smokegrenade" => "Smoke", "decoy" => "Decoy",
        "knife" | "knife_t" | "knife_canis" | "knife_ct" => "Knife",
        "world" | "worldspawn" => "Мир", "fall" => "Падение", "trigger_hurt" => "Урон",
        _ => "",
    };
    if !mapped.is_empty() {
        return mapped.to_string();
    }
    if w.starts_with("knife") {
        return "Knife".to_string();
    }
    if w.starts_with("awp") {
        return "AWP".to_string();
    }
    if w.contains("grenade") || w == "molotov" || w == "inferno" {
        let mut out = String::new();
        for (i, part) in w.split('_').enumerate() {
            if i > 0 {
                out.push(' ');
            }
            let mut ch = part.chars();
            if let Some(c) = ch.next() {
                out.extend(c.to_uppercase());
                out.push_str(ch.as_str());
            }
        }
        return out;
    }
    if w.is_empty() {
        "?".to_string()
    } else {
        w.replace('_', " ").to_uppercase()
    }
}

fn weapon_family(weapon: &str) -> &'static str {
    let w = weapon.to_lowercase();
    if w.starts_with("knife") {
        return "knife";
    }
    if w.starts_with("awp") {
        return "awp";
    }
    if w == "taser" {
        return "zeus";
    }
    if GRENADE_WORDS.contains(&w.as_str()) || w.contains("grenade") {
        return "grenade";
    }
    if matches!(w.as_str(), "world" | "worldspawn" | "fall" | "drown" | "trigger_hurt") {
        return "world";
    }
    "gun"
}

fn ev_i32(ge: &GameEvent, key: &str) -> Option<i32> {
    match ge.get_value(key).ok()? {
        EventValue::Int(x) => Some(*x),
        EventValue::Byte(x) => Some(*x as i32),
        EventValue::U64(x) => Some(*x as i32),
        EventValue::Float(x) => Some(*x as i32),
        _ => None,
    }
}
fn ev_bool(ge: &GameEvent, key: &str) -> bool {
    matches!(ge.get_value(key).ok(), Some(EventValue::Bool(true)))
}
fn ev_str(ge: &GameEvent, key: &str) -> String {
    match ge.get_value(key).ok() {
        Some(EventValue::String(s)) => s.clone(),
        _ => String::new(),
    }
}

#[derive(Default, Clone)]
struct UInfo {
    userid: u32,
    steamid: String,
    name: String,
    fake: bool,
}

#[derive(Clone, Debug)]
struct RawDeath {
    tick: u32,
    userid: i32,
    attacker: i32,
    weapon: String,
    headshot: bool,
    noscope: bool,
    penetrated: bool,
    thrusmoke: bool,
    blind: bool,
    inair: bool,
}

#[derive(Clone, Debug)]
struct RuleEnd {
    tick: u32,
    winner: u8, // 2 = T, 3 = CT
    code: i32,
}

#[derive(Default)]
struct Collector {
    map_name: String,
    server_name: String,
    userinfo: HashMap<u32, UInfo>,
    userinfo_order: Vec<u32>,
    names: HashMap<u64, String>,
    ctrl_team: HashMap<u64, u8>,
    team_hist: HashMap<u64, Vec<(u32, u8)>>,
    deaths: Vec<RawDeath>,
    rule_ends: Vec<RuleEnd>,
    prev_status: i32,
    warmup: bool,
    warmup_hist: Vec<(u32, bool)>,
    prestarts: Vec<u32>,
    defuses: Vec<(u32, i32)>,
    plants: Vec<(u32, i32)>,
}

impl Collector {
    fn feed_game_event(&mut self, ctx: &Context, ge: &GameEvent) {
        let tick = ctx.tick();
        match ge.name() {
            "player_death" => {
                let userid = ev_i32(ge, "userid").unwrap_or(-1);
                let attacker = ev_i32(ge, "attacker").unwrap_or(65535);
                self.deaths.push(RawDeath {
                    tick,
                    userid,
                    attacker,
                    weapon: ev_str(ge, "weapon"),
                    headshot: ev_bool(ge, "headshot"),
                    noscope: ev_bool(ge, "noscope"),
                    penetrated: ev_i32(ge, "penetrated").unwrap_or(0) != 0,
                    thrusmoke: ev_bool(ge, "thrusmoke"),
                    blind: ev_bool(ge, "attackerblind"),
                    inair: ev_bool(ge, "attackerinair"),
                });
            }
            "round_prestart" => self.prestarts.push(tick),
            "bomb_defused" => {
                if let Some(u) = ev_i32(ge, "userid") {
                    self.defuses.push((tick, u));
                }
            }
            "bomb_planted" => {
                if let Some(u) = ev_i32(ge, "userid") {
                    self.plants.push((tick, u));
                }
            }
            _ => {}
        }
    }

    fn feed_tick_start(&mut self, ctx: &Context) {
        let tick = ctx.tick();
        if let Ok(e) = ctx.entities().get_by_class_name("CCSGameRulesProxy") {
            let status: Option<i32> = try_property!(e, i32, "m_pGameRules.m_iRoundWinStatus");
            let reason: Option<i32> = try_property!(e, i32, "m_pGameRules.m_eRoundWinReason");
            let warmup: Option<bool> = try_property!(e, bool, "m_pGameRules.m_bWarmupPeriod");
            if let Some(w) = warmup {
                if w != self.warmup || self.warmup_hist.is_empty() {
                    self.warmup = w;
                    self.warmup_hist.push((tick, w));
                }
            }
            if let Some(st) = status {
                if self.prev_status == 0 && (st == 2 || st == 3) {
                    self.rule_ends.push(RuleEnd {
                        tick: tick.saturating_sub(1),
                        winner: st as u8,
                        code: reason.unwrap_or(0),
                    });
                }
                self.prev_status = st;
            }
        }
    }

    fn feed_entity(&mut self, ctx: &Context, _event: EntityEvents, entity: &Entity) {
        if std::env::var("HLTC_DEBUG").is_ok() && self.deaths.is_empty() {
            static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if n < 12 {
                let sid: Option<u64> = try_property!(entity, u64, "m_steamID");
                let team: Option<i32> = try_property!(entity, i32, "m_iTeamNum");
                let name: Option<String> = try_property!(entity, String, "m_iszPlayerName");
                eprintln!("[dbg] tick={} ent class={} sid={:?} team={:?} name={:?}", ctx.tick(), entity.class().name(), sid, team, name);
            }
        }
        if entity.class().name() != "CCSPlayerController" {
            return;
        }
        let steamid: Option<u64> = try_property!(entity, u64, "m_steamID");
        let steamid = match steamid {
            Some(s) if s > 0 => s,
            _ => return,
        };
        if let Some(name) = try_property!(entity, String, "m_iszPlayerName") {
            if !name.is_empty() {
                self.names.insert(steamid, name);
            }
        }
        if let Some(team) = try_property!(entity, i32, "m_iTeamNum") {
            if team == 2 || team == 3 {
                let t = team as u8;
                if self.ctrl_team.get(&steamid).copied() != Some(t) {
                    self.ctrl_team.insert(steamid, t);
                    self.team_hist.entry(steamid).or_default().push((ctx.tick(), t));
                }
            }
        }
    }

    fn feed_string_table(&mut self, _ctx: &Context, table: &StringTable) {
        if table.name() != "userinfo" {
            return;
        }
        for row in table.iter() {
            let Some(v) = row.value() else { continue };
            if let Ok(info) = CMsgPlayerInfo::decode(v) {
                let userid = info.userid();
                let u = userid as u32;
                let steamid = if info.steamid() != 0 { info.steamid() } else { info.xuid() };
                let name = info.name().to_string();
                let fake = info.fakeplayer() || info.ishltv();
                if !self.userinfo.contains_key(&u) {
                    self.userinfo_order.push(u);
                }
                self.userinfo.insert(
                    u,
                    UInfo { userid: u, steamid: steamid.to_string(), name, fake },
                );
            }
        }
    }

    fn feed_svc_message(&mut self, _ctx: &Context, msg_type: SvcMessages, msg: &[u8]) {
        if msg_type == SvcMessages::SvcServerInfo {
            if let Ok(si) = CSvcMsgServerInfo::decode(msg) {
                if let Some(m) = si.map_name.as_ref() {
                    self.map_name = m.clone();
                }
                if let Some(h) = si.host_name.as_ref() {
                    self.server_name = h.clone();
                }
            }
        }
    }
}

// --------------------------- analysis build ---------------------------

#[derive(Clone, Debug)]
struct KillRec {
    tick: i64,
    attacker: String,
    attacker_name: String,
    victim: String,
    victim_name: String,
    weapon: String,
    headshot: bool,
    noscope: bool,
    penetrated: bool,
    thrusmoke: bool,
    blind: bool,
    inair: bool,
}

impl KillRec {
    fn uid(&self) -> &str {
        &self.attacker
    }
}

fn build_segments(
    kills: &[KillRec],
    prev_tick: i64,
    end_tick: i64,
    winning: bool,
    clutch: i64,
    defuse_tick: i64,
) -> Vec<[i64; 2]> {
    if kills.is_empty() {
        return vec![];
    }
    let mut clusters: Vec<Vec<&KillRec>> = vec![vec![&kills[0]]];
    for k in &kills[1..] {
        let last = clusters.last().unwrap().last().unwrap();
        if k.tick - last.tick > CUT_GAP_TICKS {
            clusters.push(vec![k]);
        } else {
            clusters.last_mut().unwrap().push(k);
        }
    }
    let mut segs: Vec<[i64; 2]> = vec![];
    for (ci, cl) in clusters.iter().enumerate() {
        let is_first = ci == 0;
        let is_last = ci == clusters.len() - 1;
        let first_tick = cl.first().unwrap().tick;
        let last_tick = cl.last().unwrap().tick;
        let mut s0 = first_tick - if is_first { PRE_TICKS } else { CUT_BEFORE_TICKS };
        if is_first {
            s0 = s0.max(prev_tick);
        }
        s0 = s0.max(0);
        let mut e0 = last_tick + if is_last { POST_TICKS } else { CUT_AFTER_TICKS };
        if is_last {
            if winning || clutch > 0 || defuse_tick > 0 {
                e0 = e0.max(end_tick + ROUND_END_POST_TICKS);
            }
            if defuse_tick > 0 {
                e0 = e0.max(defuse_tick + ROUND_END_POST_TICKS);
            }
            if end_tick - last_tick <= ROUND_END_INCLUDE_GAP {
                e0 = e0.max(end_tick + TICKRATE);
            }
            e0 = e0.min(end_tick + MAX_TAIL_TICKS);
            e0 = e0.max(s0 + 2 * TICKRATE);
        } else {
            e0 = e0.max(s0 + 2 * TICKRATE);
            e0 = e0.min(end_tick + MAX_TAIL_TICKS);
        }
        segs.push([s0, e0]);
    }
    segs
}

fn clip_stats(segments: &[[i64; 2]]) -> (i64, i64, f64, f64) {
    if segments.is_empty() {
        return (0, 0, 0.0, 0.0);
    }
    let dur: f64 = segments.iter().map(|s| (s[1] - s[0]) as f64).sum::<f64>() / TICKRATE as f64;
    let span = (segments.last().unwrap()[1] - segments[0][0]) as f64 / TICKRATE as f64;
    (segments[0][0], segments.last().unwrap()[1], round1(dur), round1((span - dur).max(0.0)))
}

#[allow(clippy::too_many_arguments)]
fn make_highlight(
    id: String,
    round: i64,
    player: &str,
    steamid: &str,
    team: &str,
    kind: &str,
    category: &str,
    reasons: Vec<String>,
    kills_count: i64,
    kills: Vec<Kill>,
    tags: Vec<String>,
    score: i64,
    segments: Vec<[i64; 2]>,
    first_kill_tick: i64,
    last_kill_tick: i64,
    round_end_tick: i64,
    round_winner: &str,
    clutch: i64,
    defuse_tick: i64,
    funny: Option<Funny>,
) -> Highlight {
    let (start_tick, end_tick, duration, cut_seconds) = clip_stats(&segments);
    Highlight {
        id,
        round,
        player: player.to_string(),
        steamid: steamid.to_string(),
        team: team.to_string(),
        kind: kind.to_string(),
        category: category.to_string(),
        reasons,
        kills_count,
        kills,
        tags,
        score,
        segments,
        start_tick,
        end_tick,
        first_kill_tick,
        last_kill_tick,
        round_end_tick,
        round_winner: round_winner.to_string(),
        clutch,
        defuse_tick,
        funny,
        start_clock: fmt_clock(start_tick),
        end_clock: fmt_clock(end_tick),
        duration,
        cut_seconds,
        rank: 0,
    }
}

thread_local! {
    static COLLECTOR: std::cell::RefCell<Collector> = std::cell::RefCell::new(Collector::default());
}

#[derive(Default)]
struct SharedCollector;

impl Observer for SharedCollector {
    fn interests(&self) -> Interests {
        Interests::ENTITY_STATE
            | Interests::ENTITY_EVENTS
            | Interests::STRING_TABLE_STATE
            | Interests::STRING_TABLE_ENTRIES
            | Interests::BASE_GAME_EVENT
            | Interests::TICK_START
            | Interests::SVC_MESSAGE
    }
    fn on_game_event(&mut self, ctx: &Context, ge: &GameEvent) -> ObserverResult {
        COLLECTOR.with(|c| c.borrow_mut().feed_game_event(ctx, ge));
        Ok(())
    }
    fn on_tick_start(&mut self, ctx: &Context) -> ObserverResult {
        COLLECTOR.with(|c| c.borrow_mut().feed_tick_start(ctx));
        Ok(())
    }
    fn on_entity(&mut self, ctx: &Context, event: EntityEvents, entity: &Entity) -> ObserverResult {
        COLLECTOR.with(|c| c.borrow_mut().feed_entity(ctx, event, entity));
        Ok(())
    }
    fn on_string_table(&mut self, ctx: &Context, table: &StringTable, _updated: &[i32]) -> ObserverResult {
        if std::env::var("HLTC_DEBUG").is_ok() {
            static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            if N.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 10 {
                eprintln!("[dbg] string_table tick={} name={} rows={}", ctx.tick(), table.name(), table.iter().count());
            }
        }
        COLLECTOR.with(|c| c.borrow_mut().feed_string_table(ctx, table));
        Ok(())
    }
    fn on_svc_message(&mut self, ctx: &Context, msg_type: SvcMessages, msg: &[u8]) -> ObserverResult {
        COLLECTOR.with(|c| c.borrow_mut().feed_svc_message(ctx, msg_type, msg));
        Ok(())
    }
}

pub fn analyze_demo(demo_path: &Path) -> Result<Analysis, String> {
    COLLECTOR.with(|c| {
        *c.borrow_mut() = Collector::default();
    });
    let file = File::open(demo_path).map_err(|e| format!("Не открыть демку: {}", e))?;
    let mut parser = Parser::from_reader(BufReader::new(file)).map_err(|e| format!("Не демка: {}", e))?;
    parser.register_observer::<SharedCollector>();
    parser.run_to_end().map_err(|e| format!("Ошибка разбора демки: {}", e))?;
    let col = COLLECTOR.with(|c| std::mem::take(&mut *c.borrow_mut()));
    build_analysis(col, demo_path)
}

fn build_analysis(col: Collector, demo_path: &Path) -> Result<Analysis, String> {
    // ---------- players ----------
    let mut players: Vec<(String, String)> = vec![]; // (steamid, name) in userinfo order
    let mut seen_sid: HashSet<String> = HashSet::new();
    let mut uid_to_sid: HashMap<u32, String> = HashMap::new();
    let mut uid_to_name: HashMap<u32, String> = HashMap::new();
    let order: Vec<u32> = if col.userinfo_order.is_empty() {
        let mut v: Vec<u32> = col.userinfo.keys().copied().collect();
        v.sort();
        v
    } else {
        col.userinfo_order.clone()
    };
    for u in order {
        if let Some(info) = col.userinfo.get(&u) {
            uid_to_sid.insert(u, info.steamid.clone());
            uid_to_name.insert(u, info.name.clone());
            if !info.fake && info.steamid != "0" && !info.name.is_empty() && seen_sid.insert(info.steamid.clone()) {
                players.push((info.steamid.clone(), info.name.clone()));
            }
        }
    }
    let names_by_sid: HashMap<String, String> = players.iter().cloned().collect();
    let player_name = |sid: &str| -> String {
        if let Some(n) = names_by_sid.get(sid) {
            return n.clone();
        }
        // fallback: по контроллерам
        if let Ok(v) = sid.parse::<u64>() {
            if let Some(n) = col.names.get(&v) {
                return n.clone();
            }
        }
        "?".to_string()
    };
    let team_at = |sid: &str, tick: i64| -> String {
        let Ok(v) = sid.parse::<u64>() else { return String::new() };
        let Some(hist) = col.team_hist.get(&v) else { return String::new() };
        let mut res: Option<u8> = None;
        for (t, tm) in hist {
            if (*t as i64) <= tick {
                res = Some(*tm);
            } else {
                break;
            }
        }
        match res {
            Some(3) => "CT".to_string(),
            Some(2) => "T".to_string(),
            _ => String::new(),
        }
    };
    let team_code_at = |sid: &str, tick: i64| -> u8 {
        let Ok(v) = sid.parse::<u64>() else { return 0 };
        let Some(hist) = col.team_hist.get(&v) else { return 0 };
        let mut res = 0u8;
        for (t, tm) in hist {
            if (*t as i64) <= tick {
                res = *tm;
            } else {
                break;
            }
        }
        res
    };

    // ---------- rounds ----------
    let rule_ends = &col.rule_ends;
    if rule_ends.is_empty() {
        return Err("В демке не найдено ни одного раунда".to_string());
    }
    struct Round {
        number: i64,
        end_tick: i64,
        winner: &'static str,
        reason: &'static str,
    }
    let rounds: Vec<Round> = rule_ends
        .iter()
        .enumerate()
        .map(|(i, r)| Round {
            number: (i + 1) as i64,
            end_tick: r.tick as i64,
            winner: if r.winner == 3 { "CT" } else { "T" },
            reason: match r.code {
                1 => "bomb_exploded",
                7 => "bomb_defused",
                8 => "t_killed",
                9 => "ct_killed",
                _ => "other",
            },
        })
        .collect();
    let end_ticks: Vec<i64> = rounds.iter().map(|r| r.end_tick).collect();
    let mut start_ticks: Vec<i64> = vec![];
    let mut prev_end = 0i64;
    for r in &rounds {
        let mut st = prev_end;
        for t in &col.prestarts {
            let tt = *t as i64;
            if tt > prev_end && tt <= r.end_tick {
                st = tt;
                break;
            }
        }
        start_ticks.push(st);
        prev_end = r.end_tick;
    }
    let warmup_at = |tick: i64| -> bool {
        let mut res = false;
        for (t, w) in &col.warmup_hist {
            if (*t as i64) <= tick {
                res = *w;
            } else {
                break;
            }
        }
        res
    };
    let round_index_for_tick = |tick: i64| -> Option<usize> {
        let i = end_ticks.partition_point(|&e| e < tick);
        if i >= end_ticks.len() {
            return None;
        }
        if tick < start_ticks[i] || tick > end_ticks[i] {
            return None;
        }
        Some(i)
    };
    let uid_sid = |uid: i32| -> String {
        if uid < 0 || uid >= 64 {
            return String::new();
        }
        uid_to_sid.get(&(uid as u32)).cloned().unwrap_or_default()
    };

    // ---------- deaths mapped to rounds ----------
    let mut deaths_by_round: BTreeMap<usize, Vec<KillRec>> = BTreeMap::new();
    for d in &col.deaths {
        let tick = d.tick as i64;
        if warmup_at(tick) {
            continue;
        }
        let Some(idx) = round_index_for_tick(tick) else { continue };
        let victim = uid_sid(d.userid);
        let attacker = uid_sid(d.attacker);
        let victim_name = if !victim.is_empty() {
            player_name(&victim)
        } else {
            uid_to_name.get(&(d.userid.max(0) as u32)).cloned().unwrap_or_else(|| "?".to_string())
        };
        let attacker_name = if attacker.is_empty() {
            String::new()
        } else {
            player_name(&attacker)
        };
        deaths_by_round.entry(idx).or_default().push(KillRec {
            tick,
            attacker,
            attacker_name,
            victim,
            victim_name,
            weapon: d.weapon.clone(),
            headshot: d.headshot,
            noscope: d.noscope,
            penetrated: d.penetrated,
            thrusmoke: d.thrusmoke,
            blind: d.blind,
            inair: d.inair,
        });
    }
    let total_kills: i64 = deaths_by_round.values().map(|v| v.len() as i64).sum();

    // ---------- highlights ----------
    let mut highlights: Vec<Highlight> = vec![];
    let mut score = Score::default();
    let mut knife_round = false;

    for (idx, r) in rounds.iter().enumerate() {
        let rnd_no = r.number;
        let end_tick = r.end_tick;
        let prev_tick = if idx > 0 { rounds[idx - 1].end_tick } else { 0 };
        let winner = r.winner;
        let reason = r.reason;
        let sample_tick = (prev_tick + end_tick) / 2;
        let round_deaths: Vec<KillRec> = deaths_by_round.get(&idx).cloned().unwrap_or_default();
        let team_of = |sid: &str| -> String { team_at(sid, sample_tick) };

        let mut enemy_kills: Vec<&KillRec> = vec![];
        for k in &round_deaths {
            let at = team_of(&k.attacker);
            let vt = team_of(&k.victim);
            if !k.attacker.is_empty()
                && !k.victim.is_empty()
                && k.attacker != k.victim
                && !at.is_empty()
                && !vt.is_empty()
                && at != vt
            {
                enemy_kills.push(k);
            }
        }
        if std::env::var("HLTC_DEBUG").is_ok() && idx <= 2 {
            eprintln!(
                "[dbg] round idx={} sample={} deaths={} enemy_kills={} players={} uid_map={} ctrl_teams={} hist_keys={}",
                idx, sample_tick, round_deaths.len(), enemy_kills.len(), players.len(), uid_to_sid.len(), col.ctrl_team.len(), col.team_hist.len()
            );
            for k in round_deaths.iter().take(4) {
                eprintln!("[dbg]   kill {} att={:?} att_sid={:?} team={:?} vic_sid={:?} team={:?}", k.tick, k.attacker_name, k.attacker, team_of(&k.attacker), k.victim, team_of(&k.victim));
            }
        }
        let all_knife = !enemy_kills.is_empty()
            && enemy_kills.iter().all(|k| k.weapon.to_lowercase().starts_with("knife"));
        if all_knife && idx == 0 {
            knife_round = true;
            continue;
        }
        // Счёт матча ведём по командам, а не по сторонам: после смены сторон в перерыве
        // (и в овертаймах) победитель раунда засчитывается той стороне, за которую эта команда
        // играет в конце матча. Иначе получается бессмыслица вроде 10:11 при игре до 13.
        let final_tick = rounds.last().map(|r| r.end_tick).unwrap_or(end_tick);
        let winning_final_side = players
            .iter()
            .find_map(|(sid, _)| {
                if team_at(sid, sample_tick) == winner {
                    let ft = team_at(sid, final_tick);
                    if !ft.is_empty() {
                        return Some(ft);
                    }
                }
                None
            })
            .unwrap_or_else(|| winner.to_string());
        if winning_final_side == "CT" {
            score.ct += 1;
        } else {
            score.t += 1;
        }

        // alive / clutch
        let mut alive: HashMap<String, bool> = HashMap::new();
        for (sid, _) in &players {
            alive.insert(sid.clone(), true);
        }
        // команды, встречающиеся в этом раунде (включая игроков вне списка userinfo)
        let mut round_players: Vec<String> = players.iter().map(|(s, _)| s.clone()).collect();
        for (sid, t) in &col.ctrl_team {
            let s = sid.to_string();
            if !round_players.contains(&s) {
                round_players.push(s);
            }
            let _ = t;
        }
        let team_code = |sid: &str| -> u8 { team_code_at(sid, sample_tick) };
        let mut clutch: HashMap<String, i64> = HashMap::new();
        let check_last_alive = |alive: &HashMap<String, bool>, clutch: &mut HashMap<String, i64>| {
            for tm in [3u8, 2u8] {
                let members: Vec<&String> = round_players
                    .iter()
                    .filter(|s| team_code(s) == tm && alive.get(*s).copied().unwrap_or(true))
                    .collect();
                if members.len() == 1 {
                    let cand = members[0].clone();
                    if !clutch.contains_key(&cand) {
                        let enemies = round_players
                            .iter()
                            .filter(|s| team_code(s) != tm && team_code(s) != 0 && alive.get(*s).copied().unwrap_or(true))
                            .count() as i64;
                        if enemies >= 1 {
                            clutch.insert(cand, enemies);
                        }
                    }
                }
            }
        };
        let mut kills_by_player: HashMap<String, Vec<KillRec>> = HashMap::new();
        for k in &round_deaths {
            let at = team_of(&k.attacker);
            let vt = team_of(&k.victim);
            if !k.attacker.is_empty()
                && !k.victim.is_empty()
                && k.attacker != k.victim
                && !at.is_empty()
                && !vt.is_empty()
                && at != vt
            {
                kills_by_player.entry(k.attacker.clone()).or_default().push(k.clone());
            }
            alive.insert(k.victim.clone(), false);
            check_last_alive(&alive, &mut clutch);
        }
        let opening_sid = enemy_kills.first().map(|k| k.attacker.clone()).unwrap_or_default();
        let opening_tick = enemy_kills.first().map(|k| k.tick).unwrap_or(0);
        let last_kill = enemy_kills.last().copied();
        let winning_killer = match last_kill {
            Some(lk) if reason.ends_with("_killed") && team_of(&lk.attacker) == winner => lk.attacker.clone(),
            _ => String::new(),
        };
        let valid_clutch: HashMap<String, i64> = clutch
            .iter()
            .filter(|(s, _)| {
                alive.get(*s).copied().unwrap_or(false)
                    && team_of(s) == winner
                    && kills_by_player.get(*s).map(|v| v.len() >= 1).unwrap_or(false)
            })
            .map(|(s, n)| (s.clone(), *n))
            .collect();
        let mut defuse_ticks: HashMap<String, i64> = HashMap::new();
        for (t, uid) in &col.defuses {
            let tt = *t as i64;
            if tt > prev_tick && tt <= end_tick {
                let sid = uid_sid(*uid);
                if !sid.is_empty() {
                    defuse_ticks.insert(sid, tt);
                }
            }
        }
        let mut plant_sids: HashSet<String> = HashSet::new();
        for (t, uid) in &col.plants {
            let tt = *t as i64;
            if tt > prev_tick && tt <= end_tick {
                let sid = uid_sid(*uid);
                if !sid.is_empty() {
                    plant_sids.insert(sid);
                }
            }
        }

        let mut candidates: Vec<String> = vec![];
        for s in kills_by_player.keys().chain(valid_clutch.keys()).chain(defuse_ticks.keys()) {
            if !candidates.contains(s) {
                candidates.push(s.clone());
            }
        }
        candidates.sort();

        for s in &candidates {
            let ks: Vec<KillRec> = kills_by_player.get(s).cloned().unwrap_or_default();
            let n = ks.len() as i64;
            let cl = valid_clutch.get(s).copied().unwrap_or(0);
            let defuse_tick = defuse_ticks.get(s).copied().unwrap_or(0);
            let pname = {
                let pn = player_name(s);
                if pn == "?" {
                    ks.first().map(|k| k.attacker_name.clone()).filter(|x| !x.is_empty()).unwrap_or(pn)
                } else {
                    pn
                }
            };
            let team = team_of(s);
            let slug = slugify(&pname, s);
            let defuse_separate = defuse_tick > 0 && (ks.is_empty() || defuse_tick - ks.last().unwrap().tick > DEFUSE_ATTACH_TICKS);
            let defuse_attached = defuse_tick > 0 && !defuse_separate;

            if !ks.is_empty() {
                let is_opening = opening_sid == *s && ks[0].tick == opening_tick;
                let is_winning = winning_killer == *s && ks.last().map(|k| k.tick) == last_kill.map(|k| k.tick);
                let fams: HashSet<&'static str> = ks.iter().map(|k| weapon_family(&k.weapon)).collect();
                let has_knife = fams.contains("knife");
                let has_grenade = fams.contains("grenade");
                let single_awp_special = n == 1 && fams.contains("awp") && (ks[0].noscope || ks[0].inair);
                let cl_attached = cl > 0 && !defuse_separate;

                let mut reasons: Vec<String> = vec![];
                if n >= 2 {
                    reasons.push("multi".into());
                }
                if cl_attached {
                    reasons.push("clutch".into());
                }
                if defuse_attached {
                    reasons.push("defuse".into());
                }
                if has_knife {
                    reasons.push("knife".into());
                }
                if has_grenade {
                    reasons.push("grenade".into());
                }
                if single_awp_special {
                    reasons.push("awp".into());
                }
                if is_winning {
                    reasons.push("winning".into());
                }
                if is_opening {
                    reasons.push("opening".into());
                }

                if !reasons.is_empty() {
                    let (kind, category): (&str, String) = if n >= 5 {
                        ("ACE", "multi".to_string())
                    } else if n == 4 {
                        ("4K", "multi".to_string())
                    } else if n == 3 {
                        ("3K", "multi".to_string())
                    } else if n == 2 {
                        ("2K", "multi".to_string())
                    } else {
                        let primary: String = KIND_PRIORITY
                            .iter()
                            .find(|c| **c != "multi" && reasons.iter().any(|r| r == *c))
                            .map(|c| c.to_string())
                            .unwrap_or_else(|| reasons[0].clone());
                        let k = match primary.as_str() {
                            "clutch" => "CLUTCH",
                            "defuse" => "DEFUSE",
                            "knife" => "KNIFE",
                            "grenade" => "GRENADE",
                            "awp" => "AWP",
                            "opening" => "OPENING",
                            "winning" => "WINNING",
                            _ => "OTHER",
                        };
                        (k, primary)
                    };
                    let mut tags: Vec<String> = vec![];
                    let base: i64 = match n {
                        5 => 110,
                        4 => 80,
                        3 => 55,
                        2 => 25,
                        _ => 18,
                    };
                    let mut bonus: i64 = 0;
                    if cl_attached {
                        tags.push(format!("CLUTCH 1v{}", cl));
                        bonus += 20 * cl;
                    }
                    if defuse_attached {
                        tags.push("DEFUSE".into());
                        bonus += 45;
                    }
                    if is_opening {
                        tags.push("OPENING KILL".into());
                        bonus += 15;
                    }
                    if is_winning {
                        tags.push("ROUND-WINNING KILL".into());
                        bonus += 10;
                    }
                    if n >= 2 && ks.iter().all(|k| k.headshot) {
                        tags.push("ALL HEADSHOTS".into());
                        bonus += 10;
                    }
                    if ks.iter().any(|k| k.noscope) {
                        tags.push("NO-SCOPE".into());
                        bonus += 12;
                    }
                    if ks.iter().any(|k| k.penetrated) {
                        tags.push("WALLBANG".into());
                        bonus += 8;
                    }
                    if ks.iter().any(|k| k.thrusmoke) {
                        tags.push("THROUGH SMOKE".into());
                        bonus += 6;
                    }
                    if ks.iter().any(|k| k.blind) {
                        tags.push("BLINDED".into());
                        bonus += 8;
                    }
                    if ks.iter().any(|k| k.inair) {
                        tags.push("IN-AIR".into());
                        bonus += 6;
                    }
                    if has_knife {
                        tags.push("KNIFE".into());
                        bonus += 8;
                    }
                    if has_grenade {
                        tags.push("GRENADE".into());
                        bonus += 6;
                    }
                    if fams.contains("awp") {
                        tags.push("AWP".into());
                        bonus += 4;
                    }
                    if fams.contains("zeus") {
                        tags.push("ZEUS".into());
                        bonus += 5;
                    }
                    if plant_sids.contains(s) && (defuse_attached || cl_attached) {
                        tags.push("PLANTED".into());
                    }
                    let segs = build_segments(
                        &ks,
                        prev_tick,
                        end_tick,
                        is_winning,
                        if cl_attached { cl } else { 0 },
                        if defuse_attached { defuse_tick } else { 0 },
                    );
                    let mut kill_list: Vec<Kill> = vec![];
                    for k in &ks {
                        let mut ktags: Vec<String> = vec![];
                        if k.headshot {
                            ktags.push("HS".into());
                        }
                        if k.noscope {
                            ktags.push("NS".into());
                        }
                        if k.penetrated {
                            ktags.push("WB".into());
                        }
                        if k.thrusmoke {
                            ktags.push("SMOKE".into());
                        }
                        if k.blind {
                            ktags.push("BLIND".into());
                        }
                        if k.inair {
                            ktags.push("AIR".into());
                        }
                        kill_list.push(Kill {
                            tick: k.tick,
                            victim: k.victim_name.clone(),
                            victim_steamid: k.victim.clone(),
                            weapon: weapon_label(&k.weapon),
                            weapon_raw: k.weapon.clone(),
                            tags: ktags,
                        });
                    }
                    highlights.push(make_highlight(
                        format!("r{:02}_{}_{}", rnd_no, slug, kind.to_lowercase()),
                        rnd_no, &pname, s, &team, kind, &category, reasons, n, kill_list, tags,
                        base + bonus, segs, ks[0].tick, ks.last().unwrap().tick, end_tick, winner,
                        if cl_attached { cl } else { 0 },
                        if defuse_attached { defuse_tick } else { 0 },
                        None,
                    ));
                }
            }

            if defuse_separate {
                let mut tags = vec!["DEFUSE".to_string()];
                let mut reasons = vec!["defuse".to_string()];
                if cl > 0 {
                    tags.push(format!("CLUTCH 1v{}", cl));
                    reasons.push("clutch".into());
                }
                if plant_sids.contains(s) {
                    tags.push("PLANTED".into());
                }
                let bonus = 45 + if cl > 0 { 20 * cl } else { 0 };
                let mut s0 = (defuse_tick - DEFUSE_PRE_TICKS).max(prev_tick).max(0);
                let mut e0 = (defuse_tick + ROUND_END_POST_TICKS).max(end_tick + TICKRATE).min(end_tick + MAX_TAIL_TICKS);
                if e0 < s0 + 2 * TICKRATE {
                    e0 = s0 + 2 * TICKRATE;
                }
                if s0 > e0 {
                    s0 = e0 - 2 * TICKRATE;
                }
                highlights.push(make_highlight(
                    format!("r{:02}_{}_defuse", rnd_no, slug),
                    rnd_no, &pname, s, &team, "DEFUSE", "defuse", reasons, 0, vec![], tags, bonus,
                    vec![[s0, e0]], defuse_tick, defuse_tick, end_tick, winner,
                    cl, defuse_tick, None,
                ));
            }
        }

        // ---------- смешные смерти (POV жертвы) ----------
        for k in &round_deaths {
            let att = k.attacker.clone();
            let vic = k.victim.clone();
            if vic.is_empty() {
                continue;
            }
            let mut wtags: Vec<String> = vec![];
            let wfam = weapon_family(&k.weapon);
            if att.is_empty() || att == vic || wfam == "world" {
                wtags.push("SELF-KILL".into());
            } else {
                let at = team_of(&att);
                let vt = team_of(&vic);
                if !at.is_empty() && at == vt {
                    wtags.push("TEAMKILL".into());
                }
                if wfam == "grenade" {
                    wtags.push("GRENADE".into());
                }
            }
            if k.thrusmoke {
                wtags.push("THROUGH SMOKE".into());
            }
            if k.blind {
                wtags.push("BLINDED".into());
            }
            if k.inair {
                wtags.push("IN-AIR".into());
            }
            if wtags.is_empty() {
                continue;
            }
            let vname = {
                let pn = player_name(&vic);
                if pn == "?" { k.victim_name.clone() } else { pn }
            };
            let vteam = team_of(&vic);
            let vslug = slugify(&vname, &vic);
            let d_tick = k.tick;
            let mut s0 = (d_tick - PRE_TICKS).max(prev_tick).max(0);
            let mut e0 = d_tick + POST_TICKS;
            if end_tick - d_tick <= ROUND_END_INCLUDE_GAP {
                e0 = e0.max(end_tick + TICKRATE);
            }
            e0 = e0.min(end_tick + MAX_TAIL_TICKS);
            if e0 < s0 + 2 * TICKRATE {
                e0 = s0 + 2 * TICKRATE;
            }
            if s0 > e0 {
                s0 = e0 - 2 * TICKRATE;
            }
            let is_self = wtags.iter().any(|t| t == "SELF-KILL");
            let funny = Funny {
                attacker: if is_self { String::new() } else { player_name(&att) },
                attacker_steamid: if is_self { String::new() } else { att.clone() },
                weapon: weapon_label(&k.weapon),
                weapon_raw: k.weapon.clone(),
                tags: wtags.clone(),
            };
            let mut tags = vec!["FUNNY DEATH".to_string()];
            tags.extend(wtags.iter().cloned());
            let sc = 20 + 8 * wtags.len() as i64;
            highlights.push(make_highlight(
                format!("r{:02}_{}_funny", rnd_no, vslug),
                rnd_no, &vname, &vic, &vteam, "FUNNY", "funny", vec!["funny".into()],
                0, vec![], tags, sc, vec![[s0, e0]], d_tick, d_tick, end_tick, winner, 0, 0,
                Some(funny),
            ));
        }
    }

    // sort & rank
    highlights.sort_by(|a, b| b.score.cmp(&a.score).then(a.start_tick.cmp(&b.start_tick)));
    let mut seen: HashMap<String, usize> = HashMap::new();
    for (i, h) in highlights.iter_mut().enumerate() {
        h.rank = (i + 1) as i64;
        if let Some(c) = seen.get_mut(&h.id) {
            *c += 1;
            h.id = format!("{}_{}", h.id, c);
        } else {
            seen.insert(h.id.clone(), 0);
        }
    }

    let first_sample = if !rounds.is_empty() { (0 + rounds[0].end_tick) / 2 } else { 0 };
    let meta_players: Vec<Player> = players
        .iter()
        .map(|(sid, name)| Player { steamid: sid.clone(), name: name.clone(), team: team_at(sid, first_sample) })
        .collect();

    let meta = Meta {
        demo: demo_path.to_string_lossy().to_string(),
        map: if col.map_name.is_empty() { "?".to_string() } else { col.map_name.clone() },
        server: col.server_name.clone(),
        tickrate: TICKRATE,
        rounds: rounds.len() as i64,
        knife_round,
        score,
        total_kills,
        rules: Rules {
            pre: PRE_TICKS as f64 / TICKRATE as f64,
            post: round1(POST_TICKS as f64 / TICKRATE as f64),
            cut_gap: CUT_GAP_TICKS as f64 / TICKRATE as f64,
            cut_after: CUT_AFTER_TICKS as f64 / TICKRATE as f64,
            cut_before: CUT_BEFORE_TICKS as f64 / TICKRATE as f64,
        },
        players: meta_players,
    };

    Ok(Analysis { meta, highlights })
}

/// Отобрать хайлайты под выбранных игроков и включённые категории (reasons ∩ categories).
pub fn filter_highlights(analysis: &Analysis, player_sids: &[String], categories: &[String]) -> Vec<Highlight> {
    let ps: HashSet<&String> = player_sids.iter().collect();
    let cs: HashSet<&String> = categories.iter().collect();
    let mut out: Vec<Highlight> = analysis
        .highlights
        .iter()
        .filter(|h| ps.contains(&h.steamid) && h.reasons.iter().any(|r| cs.contains(r)))
        .cloned()
        .collect();
    out.sort_by(|a, b| b.score.cmp(&a.score).then(a.start_tick.cmp(&b.start_tick)));
    out
}
