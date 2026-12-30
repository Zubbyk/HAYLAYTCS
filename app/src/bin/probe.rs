use source2_demo::prelude::*;
use std::collections::HashMap;
use std::fs::File;

#[derive(Default)]
struct Probe {
    events_seen: HashMap<String, usize>,
    printed_events: HashMap<String, usize>,
    tick_reports: Vec<u32>,
    printed_ticks: Vec<u32>,
    printed_tables: bool,
    connections: HashMap<String, usize>,
    warmup: Option<String>,
}

fn ev_str(ge: &GameEvent, key: &str) -> String {
    match ge.get_value(key) {
        Ok(v) => format!("{:?}", v),
        Err(_) => "<none>".to_string(),
    }
}

#[observer]
#[uses_all]
impl Probe {
    #[on_game_event]
    fn on_game_event(&mut self, ctx: &Context, ge: &GameEvent) -> ObserverResult {
        let name = ge.name().to_string();
        *self.events_seen.entry(name.clone()).or_insert(0) += 1;
        let n = self.printed_events.entry(name.clone()).or_insert(0);
        let limit = match name.as_str() {
            "player_death" => 3,
            "round_end" => 2,
            "round_start" => 4,
            "bomb_defused" | "bomb_planted" => 2,
            "player_team" => 3,
            "round_officially_ended" => 2,
            "cs_win_panel_match" | "round_announce_match_start" | "begin_new_match" | "round_announce_warmup" | "round_announce_last_round_half" | "announce_phase_end" => 1,
            _ => 2,
        };
        if (3450..=3465).contains(&ctx.tick()) || (11175..=11190).contains(&ctx.tick()) {
            let all: Vec<String> = ge.iter().map(|(k, v)| format!("{}={:?}", k, v)).collect();
            println!("TICK-RANGE tick={} {} :: {}", ctx.tick(), name, all.join(" | "));
        }
        let first = *n == 0;
        if *n < limit {
            *n += 1;
            let all: Vec<String> = ge.iter().map(|(k, v)| format!("{}={:?}", k, v)).collect();
            let prefix = if first { "NEWEVT" } else { "EVT" };
            println!("{} tick={} {} :: {}", prefix, ctx.tick(), name, all.join(" | "));
        }
        Ok(())
    }

    #[on_tick_start]
    fn on_tick_start(&mut self, ctx: &Context) -> ObserverResult {
        let t = ctx.tick();
        if !self.printed_tables && t > 2000 {
            self.printed_tables = true;
            let names: Vec<String> = ctx.game_events().iter().map(|(id, d)| format!("{}={}", id, d.name())).filter(|s| s.contains("round") || s.contains("death")).collect();
            println!("=== GAME EVENT DEFS (round/death) === {}", names.join(", "));
            println!("=== STRING TABLES at tick {} ===", t);
            for name in ["userinfo", "instancebaseline", "lightstyles"] {
                if let Ok(tb) = ctx.string_tables().get_by_name(name) {
                    let rows: Vec<_> = tb.iter().collect();
                    println!("table {} rows={}", name, rows.len());
                    if name == "userinfo" {
                        for row in rows.iter().take(12) {
                            println!("  row idx={} key={} vlen={:?}", row.index(), row.key(), row.value().map(|v| v.len()));
                            if let Some(v) = row.value() {
                                if let Ok(info) = source2_demo::proto::CMsgPlayerInfo::decode(v) {
                                    println!("    CMsgPlayerInfo: {:?}", info);
                                }
                            }
                        }
                    }
                }
            }
            println!("=== ENTITY CLASSES (player/rules related) ===");
            let mut seen = std::collections::HashSet::new();
            for e in ctx.entities().iter() {
                let cn = e.class().name().to_string();
                if (cn.contains("Player") || cn.contains("GameRules") || cn.contains("RulesProxy")) && seen.insert(cn.clone()) {
                    println!("entity class {} idx={}", cn, e.index());
                }
            }
            for e in ctx.entities().iter() {
                let cn = e.class().name();
                if cn == "CCSPlayerController" || cn == "CCSPlayerPawn" {
                    let name: Option<String> = try_property!(e, String, "m_iszPlayerName");
                    let team: Option<i32> = try_property!(e, i32, "m_iTeamNum");
                    let steamid: Option<u64> = try_property!(e, u64, "m_steamID");
                    let userid: Option<i32> = try_property!(e, i32, "m_iUserID");
                    let ping: Option<i32> = try_property!(e, i32, "m_iPing");
                    let connected: Option<bool> = try_property!(e, bool, "m_bConnected");
                    println!("  {} idx={} name={:?} team={:?} steamid={:?} userid={:?} ping={:?} connected={:?}", cn, e.index(), name, team, steamid, userid, ping, connected);
                }
                if cn == "CCSGameRulesProxy" {
                    let warm: Option<bool> = try_property!(e, bool, "m_pGameRules.m_bWarmupPeriod");
                    let freeze: Option<bool> = try_property!(e, bool, "m_pGameRules.m_bFreezePeriod");
                    println!("  CCSGameRulesProxy idx={} warmup={:?} freeze={:?}", e.index(), warm, freeze);
                }
            }
        }
        // game rules state tracking
        let t = ctx.tick();
        if let Ok(e) = ctx.entities().get_by_class_name("CCSGameRulesProxy") {
            let props = [
                "m_pGameRules.m_iNumCTWins",
                "m_pGameRules.m_iNumTerroristWins",
                "m_pGameRules.m_iRoundWinStatus",
                "m_pGameRules.m_eRoundWinReason",
                "m_pGameRules.m_iTotalRoundsPlayed",
                "m_pGameRules.m_bFreezePeriod",
                "m_pGameRules.m_bWarmupPeriod",
                "m_pGameRules.m_bRoundStarted",
                "m_pGameRules.m_iRoundTime",
                "m_pGameRules.m_fRoundStartTime",
            ];
            let mut vals = vec![];
            for p in props {
                let s = match e.get_property(p) {
                    Ok(v) => format!("{:?}", v).chars().take(28).collect::<String>(),
                    Err(_) => "-".to_string(),
                };
                vals.push(format!("{}={}", p.rsplit('.').next().unwrap_or(p), s));
            }
            let line = vals.join(" ");
            if self.warmup.as_deref() != Some(line.as_str()) {
                println!("RULES tick={} {}", t, line);
                self.warmup = Some(line);
            }
        }
        // report team changes at a few ticks
        if t == 1729 || t == 79734 || t == 114000 {
            if !self.printed_ticks.contains(&t) {
                self.printed_ticks.push(t);
                println!("=== TEAMS at tick {} ===", t);
                for e in ctx.entities().iter() {
                    if e.class().name() == "CCSPlayerController" {
                        let name: Option<String> = try_property!(e, String, "m_iszPlayerName");
                        let team: Option<i32> = try_property!(e, i32, "m_iTeamNum");
                        let steamid: Option<u64> = try_property!(e, u64, "m_steamID");
                        let userid: Option<i32> = try_property!(e, i32, "m_iUserID");
                        println!("  ctrl name={:?} team={:?} steamid={:?} userid={:?}", name, team, steamid, userid);
                    }
                }
            }
        }
        let _ = &self.tick_reports;
        Ok(())
    }

    #[on_stop]
    fn on_stop(&mut self, ctx: &Context) -> ObserverResult {
        let mut v: Vec<_> = self.events_seen.iter().map(|(k, c)| (k.clone(), *c)).collect();
        v.sort();
        println!("=== ALL EVENTS SEEN ({} types) at stop tick {} ===", v.len(), ctx.tick());
        for (k, c) in v { println!("  {}: {}", k, c); }
        Ok(())
    }

    #[on_string_table]
    fn on_string_table(&mut self, ctx: &Context, table: &StringTable) -> ObserverResult {
        if table.name() == "userinfo" {
            *self.connections.entry("userinfo".to_string()).or_insert(0) += 1;
        }
        let _ = ctx;
        Ok(())
    }
}

fn main() -> anyhow::Result<()> {
    let path = std::env::args().nth(1).expect("usage: probe <demo.dem>");
    let file = File::open(&path)?;
    let mut parser = Parser::from_reader(std::io::BufReader::new(file))?;
    parser.register_observer::<Probe>();
    let mut probe = Probe::default();
    // we can't access observer instance directly after register; events printed via observer
    let _ = &mut probe;
    parser.run_to_end()?;
    println!("DONE");
    Ok(())
}
