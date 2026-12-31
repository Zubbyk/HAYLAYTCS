#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, Manager, State};

use haylaytcs::model::*;
use haylaytcs::{analyze, demo, killfeed, library, moments, paths, pipeline, record, updater};

#[derive(Default)]
struct AppState {
    uploads: Mutex<HashMap<String, Upload>>,
    job: Mutex<Option<Job>>,
    running: Mutex<bool>,
}

struct Upload {
    #[allow(dead_code)]
    id: String,
    name: String,
    #[allow(dead_code)]
    demo_path: PathBuf,
    /// исходный файл демки, который выбрал пользователь (нужен, чтобы распаковать заново после очистки work)
    src_path: PathBuf,
    analysis: Analysis,
    slug: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct LogEntry {
    t: f64,
    msg: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct Job {
    id: String,
    state: String,
    frac: f64,
    stage: String,
    message: String,
    log: Vec<LogEntry>,
    started: f64,
    finished: Option<f64>,
    players: Vec<String>,
    categories: Vec<String>,
    quality: String,
    quality_label: String,
    total_clips: usize,
    done_clips: Vec<String>,
    results: Vec<ClipResult>,
    slug: Option<String>,
    #[serde(rename = "match")]
    match_entry: Option<LibraryMatch>,
    error: Option<String>,
}

fn now_ts() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

fn uid() -> String {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let pid = std::process::id() as u128;
    format!("{:08x}{:04x}", (nanos as u64) ^ (pid as u64 * 0x9E37_79B9), ((nanos >> 32) as u16) & 0xFFFF)
}

fn me_json() -> Value {
    json!({"name": paths::ME_NAME, "steamid": paths::ME_STEAMID})
}

/// Запущен ли процесс с повышенными правами (UAC). Windows UIPI блокирует перетаскивание
/// файлов из Проводника (средняя целостность) в окно, запущенное от администратора.
fn is_elevated() -> bool {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    unsafe {
        let mut token = windows::Win32::Foundation::HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION::default();
        let mut len = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            Some(&mut elevation as *mut _ as *mut core::ffi::c_void),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(token);
        ok && elevation.TokenIsElevated != 0
    }
}

/// Перезапустить приложение без прав администратора (через проводник, средняя целостность).
#[tauri::command]
fn restart_unelevated(app: AppHandle) -> Result<Value, String> {
    use std::os::windows::process::CommandExt;
    let exe = std::env::current_exe().map_err(|e| format!("Не найти exe: {}", e))?;
    let exe_s = exe.to_string_lossy().replace('"', "");
    // ждём ~2 с, пока текущий процесс закроется и отпустит WebView2, затем запускаем через explorer.exe
    let script = format!("/C ping -n 3 127.0.0.1 >nul & explorer.exe \"{}\"", exe_s);
    std::process::Command::new("cmd")
        .args(["/C", &script])
        .creation_flags(0x0800_0000)
        .spawn()
        .map_err(|e| format!("Не запустить перезапуск: {}", e))?;
    app.exit(0);
    Ok(json!({"ok": true}))
}

// ------------------------------ commands ------------------------------

#[tauri::command]
fn get_status(state: State<AppState>) -> Value {
    let cs2 = paths::find_cs2_exe().map(|p| p.to_string_lossy().to_string()).ok();
    let cats: Vec<Value> = pipeline::CATEGORIES
        .iter()
        .map(|c| json!({"key": c.key, "label": c.label, "hint": c.hint}))
        .collect();
    let quals: Vec<Value> = record::QUALITY_KEYS
        .iter()
        .map(|k| json!({"key": k, "label": record::quality_label(k)}))
        .collect();
    let running = *state.running.lock().unwrap();
    let accel = paths::accel_settings();
    let gpu = record::gpu_info();
    json!({
        "ok": true,
        "version": paths::VERSION,
        "out_dir": paths::out_dir().to_string_lossy(),
        "out_exists": paths::out_dir().exists(),
        "needs_out_dir": paths::needs_out_dir(),
        "elevated": is_elevated(),
        "cs2": cs2,
        "hlae": paths::tools_ok(),
        "me": me_json(),
        "categories": cats,
        "default_categories": pipeline::DEFAULT_CATEGORIES,
        "qualities": quals,
        "default_quality": "hevc26",
        "accel": {
            "gpu_encode": accel.gpu_encode,
            "overlap_encode": accel.overlap_encode,
            "parallel_pov": accel.parallel_pov,
            "low_impact": accel.low_impact,
        },
        "gpu": {
            "available": gpu.hevc.is_some() || gpu.h264.is_some(),
            "label": record::gpu_label(),
            "hevc": gpu.hevc,
            "h264": gpu.h264,
            "temp_limit_mb": 5120,
        },
        "killfeed": paths::killfeed_enabled(),
        "job_running": running,
    })
}

#[tauri::command]
fn set_killfeed(enabled: bool) -> Result<Value, String> {
    paths::save_killfeed(enabled)?;
    Ok(json!({ "ok": true, "killfeed": paths::killfeed_enabled() }))
}

#[tauri::command]
fn cache_faceit(players: std::collections::HashMap<String, killfeed::FaceitEntry>) -> Result<Value, String> {
    killfeed::merge_faceit_cache(&players)?;
    Ok(json!({ "ok": true }))
}

#[tauri::command]
fn get_faceit_cache() -> Value {
    json!(killfeed::read_faceit_cache())
}

#[tauri::command]
fn set_accel_settings(gpu_encode: bool, overlap_encode: bool, parallel_pov: bool, low_impact: bool) -> Result<Value, String> {
    let s = paths::AccelSettings { gpu_encode, overlap_encode, parallel_pov, low_impact };
    paths::save_accel_settings(&s)?;
    let a = paths::accel_settings();
    let gpu = record::gpu_info();
    Ok(json!({
        "ok": true,
        "accel": {
            "gpu_encode": a.gpu_encode,
            "overlap_encode": a.overlap_encode,
            "parallel_pov": a.parallel_pov,
            "low_impact": a.low_impact,
        },
        "gpu": {
            "available": gpu.hevc.is_some() || gpu.h264.is_some(),
            "label": record::gpu_label(),
            "hevc": gpu.hevc,
            "h264": gpu.h264,
        }
    }))
}

#[tauri::command]
fn analyze_demo(state: State<AppState>, path: String) -> Result<Value, String> {
    if updater::is_active() {
        return Err("Скачивается обновление — дождись установки или перезапусти приложение".into());
    }
    let t0 = Instant::now();
    let src = PathBuf::from(&path);
    let name = demo::copy_safe(&src)?;
    let demo_path = demo::prepare_demo(&src)?;
    let analysis = analyze::analyze_demo(&demo_path)?;
    let parse_seconds = (t0.elapsed().as_secs_f64() * 10.0).round() / 10.0;
    let slug = pipeline::demo_slug(&analysis.meta, &analysis.meta.demo);
    let id = uid();
    let mut meta = serde_json::to_value(&analysis.meta).map_err(|e| e.to_string())?;
    if let Some(o) = meta.as_object_mut() {
        o.insert("parse_seconds".into(), json!(parse_seconds));
    }
    let highlights = serde_json::to_value(&analysis.highlights).map_err(|e| e.to_string())?;
    // запоминаем демку в базе моментов (экран «Все моменты»)
    let demo_date = demo::demo_date(Path::new(&analysis.meta.demo));
    moments::register_demo(&paths::out_dir(), &analysis, &slug, &name, &path, &demo_date);
    {
        let mut ups = state.uploads.lock().unwrap();
        // активной может быть только одна демка — старые загрузки освобождаем
        ups.clear();
        ups.insert(
            id.clone(),
            Upload { id: id.clone(), name: name.clone(), demo_path, src_path: src.clone(), analysis, slug: slug.clone() },
        );
    }
    Ok(json!({
        "ok": true,
        "upload_id": id,
        "name": name,
        "meta": meta,
        "highlights": highlights,
        "slug": slug,
        "me": me_json(),
    }))
}

#[tauri::command]
fn start_job(
    app: AppHandle,
    state: State<AppState>,
    upload_id: String,
    players: Vec<String>,
    categories: Vec<String>,
    quality: String,
    highlight_ids: Option<Vec<String>>,
    two_pov: Option<bool>,
    silent: Option<bool>,
    effects: Option<bool>,
    killfeed: Option<bool>,
    faceit: Option<std::collections::HashMap<String, killfeed::FaceitEntry>>,
) -> Result<Value, String> {
    if updater::is_active() {
        return Err("Скачивается обновление — дождись установки или перезапусти приложение".into());
    }
    let (name, mut analysis, src_path) = {
        let ups = state.uploads.lock().unwrap();
        let Some(u) = ups.get(&upload_id) else {
            return Err("Сначала загрузи и проанализируй демку".into());
        };
        (u.name.clone(), u.analysis.clone(), u.src_path.clone())
    };
    let valid_sids: Vec<String> = analysis.meta.players.iter().map(|p| p.steamid.clone()).collect();
    let mut players: Vec<String> = players.into_iter().filter(|p| valid_sids.contains(p)).collect();
    let valid_cats: Vec<String> = pipeline::CATEGORIES.iter().map(|c| c.key.to_string()).collect();
    let mut categories: Vec<String> = categories.into_iter().filter(|c| valid_cats.contains(c)).collect();
    let quality = record::normalize_quality(&quality).to_string();
    let only_ids: Vec<String> = highlight_ids.unwrap_or_default().into_iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    let two_pov = two_pov.unwrap_or(false);
    let silent = silent.unwrap_or(true);
    let effects = effects.unwrap_or(false);
    let killfeed_on = killfeed.unwrap_or_else(paths::killfeed_enabled);
    let mut faceit_map = killfeed::read_faceit_cache();
    if let Some(f) = faceit {
        for (sid, e) in f {
            if !sid.trim().is_empty() {
                faceit_map.insert(sid, e);
            }
        }
    }
    let selected: Vec<Highlight> = if only_ids.is_empty() {
        if players.is_empty() {
            return Err("Выбери хотя бы одного игрока".into());
        }
        if categories.is_empty() {
            return Err("Выбери хотя бы один тип моментов".into());
        }
        analyze::filter_highlights(&analysis, &players, &categories)
    } else {
        // точечная нарезка: ровно выбранные моменты, независимо от галочек игроков/категорий
        let set: std::collections::HashSet<&str> = only_ids.iter().map(|s| s.as_str()).collect();
        let mut sel: Vec<Highlight> = analysis.highlights.iter().filter(|h| set.contains(h.id.as_str())).cloned().collect();
        sel.sort_by(|a, b| b.score.cmp(&a.score).then(a.start_tick.cmp(&b.start_tick)));
        sel
    };
    if selected.is_empty() {
        return Err(if only_ids.is_empty() {
            "Под выбранные настройки ничего не нашлось — включи другие типы моментов или игроков".into()
        } else {
            "Момент не найден в этой демке".into()
        });
    }
    if !only_ids.is_empty() {
        let mut pl: Vec<String> = vec![];
        let mut ct: Vec<String> = vec![];
        for h in &selected {
            if !pl.contains(&h.steamid) {
                pl.push(h.steamid.clone());
            }
            if !ct.contains(&h.category) {
                ct.push(h.category.clone());
            }
            for r in &h.reasons {
                if !ct.contains(r) {
                    ct.push(r.clone());
                }
            }
        }
        players = pl;
        categories = ct;
    }
    {
        let mut running = state.running.lock().unwrap();
        if *running {
            return Err("Уже идёт нарезка — дождись окончания".into());
        }
        *running = true;
    }
    // после прошлой нарезки кэш work\demos очищается — распаковываем демку заново из исходного файла
    if !PathBuf::from(&analysis.meta.demo).exists() {
        match demo::prepare_demo(&src_path) {
            Ok(p) => {
                analysis.meta.demo = p.to_string_lossy().to_string();
            }
            Err(e) => {
                *state.running.lock().unwrap() = false;
                return Err(format!("Демка больше недоступна ({}). Закинь файл заново.", e));
            }
        }
    }
    let slug = pipeline::job_slug(&analysis.meta, &analysis.meta.demo, &name, &paths::out_dir());
    let names: HashMap<&str, &str> = analysis.meta.players.iter().map(|p| (p.steamid.as_str(), p.name.as_str())).collect();
    let started = now_ts();
    let job = Job {
        id: uid(),
        state: "running".into(),
        frac: 0.0,
        stage: "prepare".into(),
        message: "Готовлю нарезку…".into(),
        log: vec![],
        started,
        finished: None,
        players: players.iter().map(|s| names.get(s.as_str()).copied().unwrap_or(s.as_str()).to_string()).collect(),
        categories: categories.clone(),
        quality: quality.clone(),
        quality_label: record::quality_label(&quality).to_string(),
        total_clips: selected.len(),
        done_clips: vec![],
        results: vec![],
        slug: Some(slug.clone()),
        match_entry: None,
        error: None,
    };
    let job_id = job.id.clone();
    {
        let mut g = state.job.lock().unwrap();
        *g = Some(job);
    }
    let total = selected.len();
    let handle = app.clone();
    let job_id_thread = job_id.clone();
    let only_ids_thread = only_ids.clone();
    std::thread::spawn(move || {
        let h = handle.clone();
        let job_id_p = job_id_thread.clone();
        let progress = move |frac: f64, stage: &str, msg: &str| {
            let st = h.state::<AppState>();
            let mut g = st.job.lock().unwrap();
            if let Some(j) = g.as_mut() {
                if j.id != job_id_p {
                    return;
                }
                j.frac = j.frac.max(frac.clamp(0.0, 1.0));
                j.stage = stage.to_string();
                j.message = msg.to_string();
                let t = now_ts() - j.started;
                let need_push = j.log.last().map(|l| l.msg != msg).unwrap_or(true);
                if need_push {
                    j.log.push(LogEntry { t, msg: msg.to_string() });
                    if j.log.len() > 120 {
                        let cut = j.log.len() - 120;
                        j.log.drain(0..cut);
                    }
                }
                if let Some(rest) = msg.strip_prefix("Готово: ") {
                    let clean = rest.trim().to_string();
                    if let Some(base) = clean.strip_suffix(" · 2 POV") {
                        // финальная 2 POV-дуэль заменяет раннюю запись «POV готов» для того же клипа
                        let early = format!("{} · POV готов", base);
                        if let Some(pos) = j.done_clips.iter().position(|x| x == &early) {
                            j.done_clips[pos] = clean;
                        } else {
                            j.done_clips.push(clean);
                        }
                    } else {
                        j.done_clips.push(clean);
                    }
                }
            }
        };
        let out_root = paths::out_dir();
        let result = pipeline::run_cut_job(&analysis, &players, &categories, &quality, &name, &out_root, &progress, true, two_pov, &only_ids_thread, silent, effects, &faceit_map, killfeed_on);
        let st = handle.state::<AppState>();
        {
            let mut g = st.job.lock().unwrap();
            if let Some(j) = g.as_mut() {
                if j.id == job_id_thread {
                    match result {
                        Ok(res) => {
                            j.results = res.results;
                            j.slug = Some(res.slug);
                            j.match_entry = Some(res.entry);
                            j.frac = 1.0;
                            j.state = "done".into();
                            j.finished = Some(now_ts());
                            j.stage = "done".into();
                            j.message = "Готово!".into();
                        }
                        Err(e) => {
                            j.state = "error".into();
                            j.error = Some(e.clone());
                            j.finished = Some(now_ts());
                            j.stage = "error".into();
                            j.message = format!("Ошибка: {}", e);
                            let t = now_ts() - j.started;
                            j.log.push(LogEntry { t, msg: format!("ОШИБКА: {}", e) });
                        }
                    }
                }
            }
        }
        // загрузку не удаляем: можно вернуться к настройкам и нарезать ещё один момент этой же демки
        *st.running.lock().unwrap() = false;
    });
    Ok(json!({"ok": true, "job_id": job_id, "total_clips": total}))
}

#[tauri::command]
fn get_job(state: State<AppState>) -> Option<Job> {
    state.job.lock().unwrap().clone()
}

#[tauri::command]
fn get_library() -> Value {
    let out = paths::out_dir();
    let lib = library::load_library(&out);
    let mut matches: Vec<LibraryMatch> = lib.matches.into_values().collect();
    matches.sort_by(|a, b| b.added_at.cmp(&a.added_at));
    json!({"ok": true, "matches": matches, "out_dir": out.to_string_lossy()})
}

#[tauri::command]
fn delete_match(state: State<AppState>, slug: String) -> Result<Value, String> {
    if *state.running.lock().unwrap() {
        return Err("Идёт нарезка — удалять матчи пока нельзя".into());
    }
    let out = paths::out_dir();
    let stats = moments::purge_match(&out, &slug)?;
    Ok(json!({
        "ok": true,
        "deleted_slugs": stats.deleted_slugs,
        "deleted_folders": stats.deleted_folders,
        "deleted_mb": stats.deleted_mb,
    }))
}

#[tauri::command]
fn set_out_dir(state: State<AppState>, path: String) -> Result<Value, String> {
    if *state.running.lock().unwrap() {
        return Err("Идёт нарезка — папку пока менять нельзя".into());
    }
    let p = paths::save_out_dir(&path)?;
    Ok(json!({"ok": true, "out_dir": p.to_string_lossy(), "needs_out_dir": false}))
}

fn round1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

/// Полный размер папки на диске (рекурсивно, без перехода по символическим ссылкам).
fn dir_size(path: &Path) -> u64 {
    let Ok(rd) = std::fs::read_dir(path) else { return 0 };
    let mut total = 0u64;
    for e in rd.flatten() {
        let p = e.path();
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_dir() {
            total += dir_size(&p);
        } else if ft.is_file() {
            if let Ok(md) = e.metadata() {
                total += md.len();
            }
        }
    }
    total
}

#[tauri::command]
fn get_moments() -> Value {
    let out = paths::out_dir();
    let mut db = moments::load(&out);
    // старые записи: если исходник ещё на месте — копируем его в архив приложения
    if moments::backfill_archives(&out, &mut db) {
        let _ = moments::save(&out, &db);
    }
    let lib = library::load_library(&out);
    // если от демки не осталось ни папки с клипами, ни архива, ни исходника — запись «призрачная», убираем
    if moments::prune_orphan_demos(&out, &mut db, &lib) {
        let _ = moments::save(&out, &db);
    }
    let mut demos: Vec<moments::MomentDemo> = db.demos.values().cloned().collect();
    demos.sort_by(|a, b| b.added_at.cmp(&a.added_at).then(a.slug.cmp(&b.slug)));
    let mut demos_json: Vec<Value> = vec![];
    let mut tot_mom = 0usize;
    let mut tot_folder_bytes = 0u64;
    let mut tot_archive_bytes = 0u64;
    for d in &demos {
        let hidden: std::collections::HashSet<&str> = db.hidden.get(&d.slug).map(|v| v.iter().map(|s| s.as_str()).collect()).unwrap_or_default();
        let mut matches: Vec<&LibraryMatch> = lib.matches.values().filter(|m| m.demo_name == d.demo_name).collect();
        // предпочитаем существующую папку и тот slug, что совпадает с базой
        matches.sort_by_key(|m| (if out.join(&m.slug).exists() { 0 } else { 1 }, if m.slug == d.slug { 0 } else { 1 }));
        let folder = matches.first().map(|m| m.slug.clone()).unwrap_or_else(|| d.slug.clone());
        let folder_path = out.join(&folder);
        let folder_exists = folder_path.exists();
        let mut clips_count = 0usize;
        let mut bytes = 0u64;
        let mut seen: std::collections::HashSet<String> = Default::default();
        let mut cut_by_id: HashMap<String, Value> = HashMap::new();
        for m in &matches {
            let mdir = out.join(&m.slug);
            for c in &m.clips {
                let Some(f) = c.file.as_ref() else { continue };
                if !seen.insert(format!("{}|{}", m.slug, c.id)) {
                    continue;
                }
                let fp = mdir.join(f.replace('/', "\\"));
                let Ok(md) = std::fs::metadata(&fp) else { continue };
                if !md.is_file() {
                    continue;
                }
                clips_count += 1;
                bytes += md.len();
                let size_mb = (md.len() as f64 / 1048576.0 * 100.0).round() / 100.0;
                let is_2pov = f.to_lowercase().ends_with("_2pov.mp4");
                cut_by_id.entry(c.id.clone()).or_insert_with(|| {
                    json!({
                        "slug": m.slug, "file": f, "path": fp.to_string_lossy(),
                        "size_mb": size_mb, "duration": c.duration, "is_2pov": is_2pov,
                        "player": c.player, "pov1_file": c.pov1_file, "pov2_file": c.pov2_file, "pov2_player": c.pov2_player,
                        "duel_layout": c.duel_layout, "duel_dead_at": c.duel_dead_at
                    })
                });
            }
        }
        let folder_bytes = if folder_exists { dir_size(&folder_path) } else { 0 };
        tot_folder_bytes += folder_bytes;
        let archive_path = d.archive_path.trim().to_string();
        let archive_exists = !archive_path.is_empty() && Path::new(&archive_path).is_file();
        let archive_bytes = if archive_exists { std::fs::metadata(&archive_path).map(|m| m.len()).unwrap_or(0) } else { 0 };
        tot_archive_bytes += archive_bytes;
        let mut visible_highlights: Vec<Value> = vec![];
        for h in &d.highlights {
            if hidden.contains(h.id.as_str()) {
                continue;
            }
            let Ok(mut v) = serde_json::to_value(h) else { continue };
            if let Some(o) = v.as_object_mut() {
                o.insert("cut".into(), cut_by_id.get(&h.id).cloned().unwrap_or(Value::Null));
            }
            visible_highlights.push(v);
        }
        let visible = visible_highlights.len();
        tot_mom += visible;
        demos_json.push(json!({
            "slug": d.slug, "map": d.map, "date": d.date, "demo_name": d.demo_name, "added_at": d.added_at,
            "rounds": d.rounds, "score": d.score, "players": d.players,
            "src_path": d.src_path,
            "src_exists": !d.src_path.trim().is_empty() && PathBuf::from(&d.src_path).exists(),
            "archive_path": archive_path, "archive_exists": archive_exists,
            "archive_mb": round1(archive_bytes as f64 / 1048576.0),
            "folder": folder, "folder_path": folder_path.to_string_lossy(), "folder_exists": folder_exists,
            "clips_count": clips_count,
            "clips_mb": round1(bytes as f64 / 1048576.0),
            "folder_mb": round1(folder_bytes as f64 / 1048576.0),
            "visible_count": visible, "total_count": d.highlights.len(),
            "highlights": visible_highlights
        }));
    }
    // сколько всего клипов и места занимает библиотека
    let mut all_clips = 0usize;
    let mut all_bytes = 0u64;
    for m in lib.matches.values() {
        for c in &m.clips {
            if let Some(f) = &c.file {
                if let Ok(md) = std::fs::metadata(out.join(&m.slug).join(f)) {
                    if md.is_file() {
                        all_clips += 1;
                        all_bytes += md.len();
                    }
                }
            }
        }
    }
    json!({
        "ok": true, "out_dir": out.to_string_lossy(),
        "favorites": db.favorites, "hidden": db.hidden,
        "demos": demos_json,
        "totals": {
            "moments": tot_mom, "demos": demos.len(), "clips": all_clips,
            "mb": round1(all_bytes as f64 / 1048576.0),
            "folder_mb": round1(tot_folder_bytes as f64 / 1048576.0),
            "archive_mb": round1(tot_archive_bytes as f64 / 1048576.0)
        }
    })
}

#[tauri::command]
fn toggle_favorite(key: String) -> Result<Value, String> {
    let out = paths::out_dir();
    let mut db = moments::load(&out);
    let fav = moments::toggle_favorite(&mut db, &key);
    moments::save(&out, &db)?;
    Ok(json!({"ok": true, "favorite": fav, "favorites": db.favorites}))
}

#[tauri::command]
fn delete_moment(state: State<AppState>, slug: String, id: String) -> Result<Value, String> {
    if *state.running.lock().unwrap() {
        return Err("Идёт нарезка — удалять моменты пока нельзя".into());
    }
    let out = paths::out_dir();
    let mut db = moments::load(&out);
    let Some(demo) = db.demos.get(&slug).cloned() else {
        return Err("Демка не найдена в базе моментов".into());
    };
    // если момент уже нарезан — сначала удаляем клип (и одиночный файл 2 POV-дуэли),
    // и только после успешного удаления скрываем момент из базы
    let lib = library::load_library(&out);
    let mut matches: Vec<&LibraryMatch> = lib.matches.values().filter(|m| m.demo_name == demo.demo_name).collect();
    matches.sort_by_key(|m| (if out.join(&m.slug).exists() { 0 } else { 1 }, if m.slug == slug { 0 } else { 1 }));
    let mut target: Option<(String, ClipResult)> = None;
    'outer: for m in &matches {
        for c in &m.clips {
            if c.id == id && c.file.is_some() {
                target = Some((m.slug.clone(), c.clone()));
                break 'outer;
            }
        }
    }
    let mut deleted_clip = false;
    if let Some((ms, clip)) = target {
        let out_root_abs = {
            let c = out.canonicalize().unwrap_or_else(|_| out.clone());
            let s = c.to_string_lossy().to_string();
            PathBuf::from(s.strip_prefix(r"\\?\").unwrap_or(&s).to_string())
        };
        let mf = clip.file.clone().unwrap_or_default();
        let fp = out_root_abs.join(&ms).join(&mf);
        if demo::is_inside(&out_root_abs, &fp) && fp.exists() {
            // если файл открыт в плеере и не удаляется — не скрываем момент и не ломаем отчёт
            if let Err(e) = std::fs::remove_file(&fp) {
                return Err(format!("Не удалось удалить клип {}: {}", fp.display(), e));
            }
            deleted_clip = true;
        }
        // одиночные файлы для переключателя POV (и старая одиночная копия 2 POV-дуэли) — best effort
        let mut extra: Vec<String> = vec![];
        if let Some(p) = &clip.pov1_file {
            extra.push(p.clone());
        }
        if let Some(p) = &clip.pov2_file {
            extra.push(p.clone());
        }
        if mf.to_lowercase().ends_with("_2pov.mp4") {
            extra.push(format!("{}.mp4", &mf[..mf.len() - "_2pov.mp4".len()]));
        }
        for rel in extra {
            if rel.is_empty() || rel == mf || rel.contains("..") {
                continue;
            }
            let xp = out_root_abs.join(&ms).join(&rel);
            if demo::is_inside(&out_root_abs, &xp) && xp.exists() {
                let _ = std::fs::remove_file(&xp);
            }
        }
        let analysis = Analysis { meta: demo.meta.clone(), highlights: demo.highlights.clone() };
        pipeline::rebuild_match_after_change(&out_root_abs, &ms, &analysis, &demo.demo_name)?;
    }
    moments::hide_moment(&mut db, &slug, &id);
    moments::save(&out, &db)?;
    Ok(json!({"ok": true, "deleted_clip": deleted_clip}))
}

#[tauri::command]
fn delete_demo_moments(state: State<AppState>, slug: String) -> Result<Value, String> {
    if *state.running.lock().unwrap() {
        return Err("Идёт нарезка — удалять пока нельзя".into());
    }
    let out = paths::out_dir();
    let stats = moments::purge_match(&out, &slug)?;
    Ok(json!({
        "ok": true,
        "deleted_slugs": stats.deleted_slugs,
        "deleted_folders": stats.deleted_folders,
        "deleted_mb": stats.deleted_mb,
    }))
}

#[tauri::command]
fn prepare_from_base(state: State<AppState>, slug: String) -> Result<Value, String> {
    if *state.running.lock().unwrap() {
        return Err("Идёт нарезка — дождись окончания".into());
    }
    let out = paths::out_dir();
    let db = moments::load(&out);
    let Some(d) = db.demos.get(&slug).cloned() else {
        return Err("Демка не найдена в базе моментов".into());
    };
    // исходник предпочитаем из архива приложения (оригинал мог быть удалён пользователем)
    let mut candidates = vec![d.archive_path.trim().to_string(), d.src_path.trim().to_string()];
    // тот же файл демки мог сохраниться в архиве другого матча
    for other in db.demos.values() {
        if other.slug != d.slug && !d.demo_name.is_empty() && other.demo_name == d.demo_name {
            candidates.push(other.archive_path.trim().to_string());
        }
    }
    let src_s = candidates.into_iter().find(|p| !p.is_empty() && PathBuf::from(p).is_file()).unwrap_or_default();
    if src_s.is_empty() {
        return Err("Демка не найдена ни в архиве, ни по исходному пути. Закинь файл демки заново — приложение снова сохранит его копию в архив.".into());
    }
    let src = PathBuf::from(&src_s);
    let demo_path = demo::prepare_demo(&src)?;
    let mut analysis = Analysis { meta: d.meta.clone(), highlights: d.highlights.clone() };
    analysis.meta.demo = demo_path.to_string_lossy().to_string();
    let id = uid();
    let meta = serde_json::to_value(&analysis.meta).map_err(|e| e.to_string())?;
    let highlights = serde_json::to_value(&analysis.highlights).map_err(|e| e.to_string())?;
    {
        let mut ups = state.uploads.lock().unwrap();
        ups.clear();
        ups.insert(id.clone(), Upload { id: id.clone(), name: d.demo_name.clone(), demo_path, src_path: src, analysis, slug: d.slug.clone() });
    }
    Ok(json!({"ok": true, "upload_id": id, "name": d.demo_name, "meta": meta, "highlights": highlights, "slug": d.slug, "me": me_json()}))
}

#[tauri::command]
fn open_folder(slug: Option<String>) -> Result<Value, String> {
    let out = paths::out_dir();
    let mut target = out.clone();
    if let Some(s) = slug.as_ref() {
        if !s.is_empty() && !s.contains("..") && !s.contains('/') && !s.contains('\\') {
            let cand = out.join(s);
            if cand.exists() {
                target = cand;
            }
        }
    }
    std::fs::create_dir_all(&out).map_err(|e| format!("Не создать {}: {}", out.display(), e))?;
    open::that(&target).map_err(|e| format!("Не получилось открыть проводник: {}", e))?;
    Ok(json!({"ok": true, "path": target.to_string_lossy()}))
}

#[tauri::command]
fn reveal_clip(slug: String, file: String) -> Result<Value, String> {
    let out = paths::out_dir();
    if slug.is_empty() || slug.contains("..") || slug.contains('/') || slug.contains('\\') {
        return Err("Некорректная папка".into());
    }
    if file.is_empty() || file.contains("..") {
        return Err("Некорректный файл".into());
    }
    let folder = out.join(&slug);
    let fp = folder.join(&file);
    if !fp.exists() {
        return Err("Клип не найден на диске".into());
    }
    let root_abs = {
        let c = out.canonicalize().unwrap_or_else(|_| out.clone());
        let s = c.to_string_lossy().to_string();
        PathBuf::from(s.strip_prefix(r"\\?\").unwrap_or(&s).to_string())
    };
    if !demo::is_inside(&root_abs, &fp) {
        return Err("Клип вне папки хайлайтов".into());
    }
    let abs = fp.canonicalize().unwrap_or_else(|_| fp.clone());
    let abs_s = abs.to_string_lossy().to_string();
    let clean = abs_s.strip_prefix(r"\\?\").unwrap_or(&abs_s).to_string();
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("explorer")
            .arg(format!("/select,{}", clean))
            .creation_flags(0x0800_0000)
            .spawn()
            .map_err(|e| format!("Не получилось открыть проводник: {}", e))?;
    }
    #[cfg(not(windows))]
    {
        open::that(&folder).map_err(|e| format!("Не получилось открыть проводник: {}", e))?;
    }
    Ok(json!({"ok": true, "path": clean}))
}

#[tauri::command]
fn quit_app(app: AppHandle) {
    app.exit(0);
}

#[tauri::command]
fn check_update() -> Result<updater::UpdateInfo, String> {
    updater::check_and_store()
}

#[tauri::command]
fn start_update(app: AppHandle, state: State<AppState>) -> Result<Value, String> {
    if *state.running.lock().unwrap() {
        return Err("Идёт нарезка — дождись её окончания, потом обновись".into());
    }
    updater::start_install(app)?;
    Ok(json!({"ok": true, "status": updater::status()}))
}

#[tauri::command]
fn get_update_status() -> Value {
    json!(updater::status())
}

// ------------------------------ CLI mode ------------------------------

fn run_cli(args: &[String]) {
    match args.get(1).map(|s| s.as_str()) {
        Some("--version") => println!("HAYLAYTCS {}", paths::VERSION),
        Some("--analyze") => {
            let Some(demo_arg) = args.get(2) else { eprintln!("usage: --analyze <demo> [out.json]"); return };
            let dem = match demo::prepare_demo(std::path::Path::new(demo_arg)) {
                Ok(p) => p,
                Err(e) => { eprintln!("prepare error: {}", e); std::process::exit(1); }
            };
            let t0 = Instant::now();
            match analyze::analyze_demo(&dem) {
                Ok(res) => {
                    println!(
                        "analyze {:.2}s map={} rounds={} kills={} highlights={} score CT {} : {} T",
                        t0.elapsed().as_secs_f64(), res.meta.map, res.meta.rounds, res.meta.total_kills, res.highlights.len(), res.meta.score.ct, res.meta.score.t
                    );
                    if let Some(out) = args.get(3) {
                        let _ = std::fs::write(out, serde_json::to_string_pretty(&res).unwrap_or_default());
                    }
                }
                Err(e) => { eprintln!("analyze error: {}", e); std::process::exit(1); }
            }
        }
        Some("--cut") => {
            if args.len() < 6 {
                eprintln!("usage: --cut <demo> <out_dir> <players_csv> <types_csv|all> [quality]");
                return;
            }
            let demo_arg = PathBuf::from(&args[2]);
            let out_dir = PathBuf::from(&args[3]);
            let players_q: Vec<String> = args[4].split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
            let cats: Vec<String> = if args[5] == "all" {
                pipeline::DEFAULT_CATEGORIES.iter().map(|s| s.to_string()).collect()
            } else {
                args[5].split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
            };
            let quality = args.get(6).cloned().unwrap_or_else(|| "hevc26".to_string());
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
                }
            }
            let faceit_cli = killfeed::read_faceit_cache();
            let res = pipeline::run_cut_job(
                &analysis, &sids, &cats, &quality, &demo_arg.file_name().unwrap_or_default().to_string_lossy(), &out_dir,
                &|frac, stage, msg| println!("[{:>3}%] ({}) {}", (frac * 100.0) as i64, stage, msg),
                true,
                false,
                &[],
                false,
                false,
                &faceit_cli,
                paths::killfeed_enabled(),
            );
            match res {
                Ok(r) => {
                    println!("DONE: {} clips -> {}", r.results.len(), r.out_dir.display());
                    for c in &r.results {
                        println!("  {:<5} {:<40} {:?} s · {} MB", c.status, c.file.clone().unwrap_or_default(), c.duration, c.size_mb);
                    }
                }
                Err(e) => { eprintln!("JOB ERROR: {}", e); std::process::exit(1); }
            }
        }
        _ => eprintln!("unknown CLI args: {:?}", args),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() > 1 {
        run_cli(&args);
        return;
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![
            get_status,
            set_accel_settings,
            set_killfeed,
            cache_faceit,
            get_faceit_cache,
            analyze_demo,
            start_job,
            get_job,
            get_library,
            delete_match,
            set_out_dir,
            get_moments,
            toggle_favorite,
            delete_moment,
            delete_demo_moments,
            prepare_from_base,
            reveal_clip,
            restart_unelevated,
            open_folder,
            quit_app,
            check_update,
            start_update,
            get_update_status
        ])
        .run(tauri::generate_context!())
        .expect("error while running HAYLAYTCS");
}
