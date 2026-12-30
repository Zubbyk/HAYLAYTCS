use haylaytcs::{analyze, demo, paths};
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        eprintln!("usage: analyze_dump <demo|dem.zst> [out.json]");
        std::process::exit(2);
    }
    let t0 = Instant::now();
    let dem = match demo::prepare_demo(std::path::Path::new(&args[1])) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("prepare error: {}", e);
            std::process::exit(1);
        }
    };
    let t1 = Instant::now();
    let res = match analyze::analyze_demo(&dem) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("analyze error: {}", e);
            std::process::exit(1);
        }
    };
    let t2 = Instant::now();
    println!(
        "root={} prepare={:.2}s analyze={:.2}s total={:.2}s",
        paths::app_root().display(),
        (t1 - t0).as_secs_f64(),
        (t2 - t1).as_secs_f64(),
        (t2 - t0).as_secs_f64()
    );
    println!(
        "map={} server={} rounds={} kills={} highlights={} score CT {} : {} T knife_round={}",
        res.meta.map, res.meta.server, res.meta.rounds, res.meta.total_kills, res.highlights.len(), res.meta.score.ct, res.meta.score.t, res.meta.knife_round
    );
    for p in &res.meta.players {
        println!("  player {} {} team={}", p.steamid, p.name, p.team);
    }
    for h in res.highlights.iter().take(20) {
        println!(
            "  #{} R{} {} {} score={} {}..{} dur={} cut={} segs={} | {}",
            h.rank, h.round, h.kind, h.player, h.score, h.start_clock, h.end_clock, h.duration, h.cut_seconds, h.segments.len(), h.tags.join(", ")
        );
    }
    if args.len() >= 3 {
        let json = serde_json::to_string_pretty(&res).unwrap();
        std::fs::write(&args[2], json).unwrap();
        println!("written {}", args[2]);
    }
}
