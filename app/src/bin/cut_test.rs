use haylaytcs::{analyze, demo, killfeed, paths, pipeline};
use std::path::PathBuf;
use std::time::Instant;

fn main() {
    // usage: cut_test <demo> <out_dir> <players_csv> <types_csv|all> [quality]
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 5 {
        eprintln!("usage: cut_test <demo> <out_dir> <players_csv> <types_csv|all> [quality]");
        std::process::exit(2);
    }
    let demo_arg = PathBuf::from(&args[1]);
    let out_dir = PathBuf::from(&args[2]);
    let players_q: Vec<String> = args[3].split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    let cats: Vec<String> = if args[4] == "all" {
        pipeline::DEFAULT_CATEGORIES.iter().map(|s| s.to_string()).collect()
    } else {
        args[4].split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
    };
    let quality = args.get(5).cloned().unwrap_or_else(|| "hevc26".to_string());

    let dem = match demo::prepare_demo(&demo_arg) {
        Ok(p) => p,
        Err(e) => { eprintln!("prepare error: {}", e); std::process::exit(1); }
    };
    let analysis = match analyze::analyze_demo(&dem) {
        Ok(a) => a,
        Err(e) => { eprintln!("analyze error: {}", e); std::process::exit(1); }
    };
    let mut sids = vec![];
    for q in &players_q {
        let ql = q.to_lowercase();
        if let Some(p) = analysis.meta.players.iter().find(|p| p.name.to_lowercase() == ql || p.steamid == *q) {
            sids.push(p.steamid.clone());
        } else {
            eprintln!("player not found: {}", q);
            std::process::exit(1);
        }
    }
    println!("demo: {} ({} rounds, {} highlights), players {:?}, categories {:?}, quality {}", analysis.meta.map, analysis.meta.rounds, analysis.highlights.len(), players_q, cats, quality);
    let t0 = Instant::now();
    let faceit = killfeed::read_faceit_cache();
    let kf_on = paths::killfeed_enabled();
    let res = pipeline::run_cut_job(&analysis, &sids, &cats, &quality, &demo_arg.file_name().unwrap_or_default().to_string_lossy(), &out_dir, &|frac, stage, msg| {
        println!("[{:>3}%] ({}) {}", (frac * 100.0) as i64, stage, msg);
    }, true, false, &[], false, false, &faceit, kf_on);
    match res {
        Ok(r) => {
            println!("\nDONE in {} s: {} clips", t0.elapsed().as_secs(), r.results.len());
            for c in &r.results {
                println!("  {:<5} clips/{:<36} {:?} s · {} MB · cut {} / {} seg", c.status, c.file.clone().unwrap_or_default(), c.duration, c.size_mb, c.cut_seconds, c.segments);
            }
            println!("out: {}\nreport: {}", r.out_dir.display(), r.out_dir.join("index.html").display());
        }
        Err(e) => { eprintln!("JOB ERROR: {}", e); std::process::exit(1); }
    }
}
