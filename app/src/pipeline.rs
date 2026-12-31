use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::library::load_library;
use crate::model::*;
use crate::paths::VERSION;
use crate::record::read_manifest;

pub fn demo_slug(meta: &Meta, demo_path: &str) -> String {
    // имя папки матча: <карта>_<дата демки YYYY-MM-DD>
    let mut mp = String::new();
    let mut prev_us = false;
    for c in meta.map.to_lowercase().chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' {
            mp.push(c);
            prev_us = c == '_';
        } else if !prev_us {
            mp.push('_');
            prev_us = true;
        }
    }
    let mp = mp.trim_matches('_').to_string();
    let mp = if mp.is_empty() { "demo".to_string() } else { mp };
    let date = crate::demo::demo_date(Path::new(demo_path));
    format!("{}_{}", mp, date)
}

/// Итоговое имя папки матча с учётом коллизий (другая демка в тот же день на той же карте → _2, _3…).
pub fn job_slug(meta: &Meta, demo_path: &str, demo_name: &str, out_root: &Path) -> String {
    let base = demo_slug(meta, demo_path);
    let lib = load_library(out_root);
    let free = |slug: &str| -> bool {
        if let Some(m) = lib.matches.get(slug) {
            return m.demo_name == demo_name;
        }
        !out_root.join(slug).exists()
    };
    if free(&base) {
        return base;
    }
    for i in 2..200 {
        let cand = format!("{}_{}", base, i);
        if free(&cand) {
            return cand;
        }
    }
    base
}

/// Сохранить highlights.json матча (данные для базы моментов и библиотеки). HTML-отчёты больше не создаются.
pub fn write_highlights_json(
    analysis: &Analysis,
    my_player: Option<&str>,
    out_root: &Path,
    clips: &BTreeMap<String, ClipResult>,
    default_player: Option<&str>,
    slug: &str,
) -> Result<PathBuf, String> {
    let meta = &analysis.meta;
    let out_dir = out_root.join(slug);
    std::fs::create_dir_all(&out_dir).map_err(|e| format!("Не создать {}: {}", out_dir.display(), e))?;

    let mut my_sid: Option<String> = None;
    let mut my_name: Option<String> = None;
    if let Some(q) = my_player {
        let ql = q.trim().to_lowercase();
        for pl in &meta.players {
            if pl.name.to_lowercase() == ql || pl.steamid == ql {
                my_sid = Some(pl.steamid.clone());
                my_name = Some(pl.name.clone());
                break;
            }
        }
    }

    // нормализуем клипы: file = "<ник>/<файл>.mp4" (или старый "clips/<файл>")
    let mut clips_map: BTreeMap<String, Value> = BTreeMap::new();
    for (id, c) in clips {
        let Some(f) = c.file.as_ref() else { continue };
        let rel = if out_dir.join(f).exists() {
            f.clone()
        } else if out_dir.join("clips").join(f).exists() {
            format!("clips/{}", f)
        } else {
            continue;
        };
        let mut v = serde_json::to_value(c).map_err(|e| e.to_string())?;
        if let Some(obj) = v.as_object_mut() {
            obj.insert("file".into(), Value::String(rel));
        }
        clips_map.insert(id.clone(), v);
    }

    let mut meta_val = serde_json::to_value(meta).map_err(|e| e.to_string())?;
    if let Some(obj) = meta_val.as_object_mut() {
        obj.insert("version".into(), Value::String(VERSION.into()));
        obj.insert("totalHighlights".into(), json!(analysis.highlights.len()));
    }
    let payload = json!({
        "meta": meta_val,
        "highlights": analysis.highlights,
        "clips": clips_map,
        "defaultPlayer": my_sid.clone().unwrap_or_else(|| default_player.unwrap_or("all").to_string()),
        "myPlayerName": my_name,
    });
    let pretty = serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())?;
    let path = out_dir.join("highlights.json");
    std::fs::write(&path, pretty).map_err(|e| format!("Не записать highlights.json: {}", e))?;
    Ok(path)
}

// ------------------------- categories & pipeline -------------------------

pub struct Category {
    pub key: &'static str,
    pub label: &'static str,
    pub hint: &'static str,
}

pub const CATEGORIES: [Category; 9] = [
    Category { key: "multi", label: "2K и выше", hint: "2K, 3K, 4K, ACE в одном раунде" },
    Category { key: "clutch", label: "Клатчи 1vN", hint: "1v1 и сложнее: остался последним и выиграл раунд" },
    Category { key: "defuse", label: "Дефьюзы", hint: "Обезвреживание бомбы" },
    Category { key: "winning", label: "Победные килы", hint: "Последний кил раунда при победе по убийствам" },
    Category { key: "opening", label: "Первые килы раунда", hint: "Opening kill — первый кил раунда" },
    Category { key: "grenade", label: "Убийства гранатами", hint: "Убийства HE-гранатой, молотовым/зажигательной, флешкой/дымом/декоем — отдельный клип на каждый такой кил" },
    Category { key: "awp", label: "AWP: ноускоуп / в прыжке", hint: "Одиночные AWP-килы только такие; AWP в 2K+ попадает как часть мультикила" },
    Category { key: "funny", label: "Смешные смерти", hint: "Суицид, граната/молотов, тиммкил, через дым, ослеплённый, в прыжке (POV жертвы)" },
    Category { key: "knife", label: "Ножевые килы", hint: "Ножевые килы в обычных раундах; ножевой раунд в начале матча не режется" },
];

pub const DEFAULT_CATEGORIES: [&str; 9] = ["multi", "clutch", "defuse", "winning", "opening", "grenade", "awp", "funny", "knife"];

pub struct JobResult {
    pub slug: String,
    pub out_dir: PathBuf,
    pub results: Vec<ClipResult>,
    pub entry: LibraryMatch,
}

fn match_entry(slug: &str, out_dir: &Path, analysis: &Analysis, players: &[String], demo_name: &str) -> LibraryMatch {
    let meta = &analysis.meta;
    let manifest = read_manifest(out_dir);
    let mut clips: Vec<ClipResult> = manifest.into_values().collect();
    clips.sort_by(|a, b| a.rank.cmp(&b.rank).then(a.player.cmp(&b.player)));
    let total_mb = round1(
        clips
            .iter()
            .filter_map(|c| c.file.as_ref())
            .filter_map(|f| std::fs::metadata(out_dir.join(f)).ok())
            .map(|m| m.len() as f64)
            .sum::<f64>()
            / 1048576.0,
    );
    let clip_players: std::collections::HashSet<String> = clips.iter().map(|c| c.player.clone()).collect();
    let players_out: Vec<LibraryPlayer> = meta
        .players
        .iter()
        .filter(|p| players.contains(&p.steamid) || clip_players.contains(&p.name))
        .map(|p| LibraryPlayer { steamid: p.steamid.clone(), name: p.name.clone() })
        .collect();
    LibraryMatch {
        slug: slug.to_string(),
        map: meta.map.clone(),
        server: meta.server.clone(),
        rounds: meta.rounds,
        score: meta.score.clone(),
        demo_name: demo_name.to_string(),
        added_at: chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(),
        players: players_out,
        clips_count: clips.len(),
        clips,
        total_mb,
        highlights_total: analysis.highlights.len(),
    }
}

fn norm_rel(p: &str) -> String {
    p.replace('\\', "/")
}

/// Файлы, относящиеся к клипу (сам клип, 2 POV-дуэль, POV противника), включая старые имена.
fn clip_related_files(r: &ClipResult) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut add = |s: String| {
        if !s.trim().is_empty() && !out.contains(&s) {
            out.push(s);
        }
    };
    for f in [&r.file, &r.pov1_file, &r.pov2_file].into_iter().flatten() {
        let n = norm_rel(f);
        add(n.clone());
        if let Some(base) = n.strip_suffix(".mp4") {
            if let Some(stem) = base.strip_suffix("_2pov") {
                add(format!("{}.mp4", stem));
                add(format!("{}_pov2.mp4", stem));
            } else if let Some(stem) = base.strip_suffix("_pov2") {
                add(format!("{}.mp4", stem));
                add(format!("{}_2pov.mp4", stem));
            } else {
                add(format!("{}_2pov.mp4", base));
                add(format!("{}_pov2.mp4", base));
            }
        }
    }
    out
}

/// Ссылки, которые реально используются текущим манифестом.
fn manifest_refs(r: &ClipResult) -> Vec<String> {
    let mut out = Vec::new();
    for f in [&r.file, &r.pov1_file, &r.pov2_file].into_iter().flatten() {
        let n = norm_rel(f);
        if !n.is_empty() && !out.contains(&n) {
            out.push(n);
        }
    }
    out
}

/// Удалить устаревшие файлы перерезанных моментов (старый ранг файла, лишние 2 POV-дуэль/POV противника),
/// если они больше не упоминаются в манифесте.
fn cleanup_obsolete_clip_files(out_dir: &Path, old_results: &[ClipResult], manifest: &BTreeMap<String, ClipResult>) {
    let mut keep: std::collections::HashSet<String> = std::collections::HashSet::new();
    for r in manifest.values() {
        for f in manifest_refs(r) {
            keep.insert(f);
        }
    }
    for r in old_results {
        for f in clip_related_files(r) {
            if keep.contains(&f) {
                continue;
            }
            let rel = Path::new(&f);
            if rel.is_absolute() || rel.components().any(|c| !matches!(c, std::path::Component::Normal(_))) {
                continue;
            }
            let p = out_dir.join(rel);
            if p.is_file() {
                let _ = std::fs::remove_file(&p);
            }
        }
    }
}

pub fn kind_ru(kind: &str) -> &'static str {
    match kind {
        "ACE" => "ACE",
        "4K" => "4K",
        "3K" => "3K",
        "2K" => "2K",
        "CLUTCH" => "КЛАТЧ",
        "DEFUSE" => "ДЕФЬЮЗ",
        "OPENING" => "ПЕРВЫЙ КИЛ",
        "WINNING" => "ПОБЕДНЫЙ КИЛ",
        "KNIFE" => "НОЖ",
        "GRENADE" => "ГРЕНАДА",
        "FUNNY" => "СМЕШНАЯ СМЕРТЬ",
        "AWP" => "AWP",
        _ => "ХАЙЛАЙТ",
    }
}

#[allow(clippy::too_many_arguments)]
pub fn run_cut_job(
    analysis: &Analysis,
    players: &[String],
    categories: &[String],
    quality: &str,
    demo_name: &str,
    out_root: &Path,
    progress: &(dyn Fn(f64, &str, &str) + Sync),
    cleanup: bool,
    two_pov: bool,
    only_ids: &[String],
    silent: bool,
    effects: bool,
    faceit: &std::collections::HashMap<String, crate::killfeed::FaceitEntry>,
    killfeed: bool,
) -> Result<JobResult, String> {
    // тихая запись: watcher прячет окно CS2, глушит звук и возвращает фокус на весь джоб
    let _silent_guard = if silent { Some(crate::silent::SilentGuard::start()) } else { None };
    let kf = crate::killfeed::KillfeedCtx::new(killfeed, faceit.clone(), analysis.meta.players.clone());
    let selected: Vec<Highlight> = if only_ids.is_empty() {
        crate::analyze::filter_highlights(analysis, players, categories)
    } else {
        // точечная нарезка конкретных моментов (по id хайлайта)
        let set: std::collections::HashSet<&str> = only_ids.iter().map(|s| s.as_str()).collect();
        let mut v: Vec<Highlight> = analysis.highlights.iter().filter(|h| set.contains(h.id.as_str())).cloned().collect();
        v.sort_by(|a, b| b.score.cmp(&a.score).then(a.start_tick.cmp(&b.start_tick)));
        v
    };
    if selected.is_empty() {
        return Err("Нет моментов под выбранных игроков и категории".into());
    }
    let slug = job_slug(&analysis.meta, &analysis.meta.demo, demo_name, out_root);
    let out_root_abs = {
        std::fs::create_dir_all(out_root).map_err(|e| format!("Не создать {}: {}", out_root.display(), e))?;
        let c = out_root.canonicalize().unwrap_or_else(|_| out_root.to_path_buf());
        // убираем Windows-префикс \\?\ для красивых путей в интерфейсе
        let s = c.to_string_lossy().to_string();
        PathBuf::from(s.strip_prefix(r"\\?\").unwrap_or(&s).to_string())
    };
    let out_dir = out_root_abs.join(&slug);
    std::fs::create_dir_all(&out_dir).map_err(|e| format!("Не создать {}: {}", out_dir.display(), e))?;
    // чистим хвосты временных файлов от прерванных нарезок (лимит временных файлов — 5 ГБ)
    if let Ok(rd) = std::fs::read_dir(&out_dir) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if n.starts_with("_takes_") || n.starts_with("_duel_") || n.starts_with("_enc_") || n.starts_with("_recut_") {
                let p = e.path();
                if p.is_dir() { let _ = std::fs::remove_dir_all(&p); } else { let _ = std::fs::remove_file(&p); }
            }
        }
    }
    let q = crate::record::normalize_quality(quality);
    // старые записи манифеста для выбранных моментов: понадобятся, чтобы убрать устаревшие файлы после перерезки
    let old_manifest = read_manifest(&out_dir);
    let old_selected: Vec<ClipResult> = selected.iter().filter_map(|h| old_manifest.get(&h.id).cloned()).collect();

    // 2 POV: правый POV переключается на жертву каждого следующего кила
    // (для смешной смерти — убийца; для одиночного кила — единственная жертва).
    // Каждую жертву записываем только на её окне (плюс запас), а не весь клип.
    let mut pov_slots_map: std::collections::HashMap<String, Vec<crate::record::PovSlot>> = std::collections::HashMap::new();
    let mut clones: Vec<Highlight> = vec![];
    if two_pov {
        for h in &selected {
            let targets = crate::record::pov_targets_for(analysis, h);
            let slots = crate::record::pov_slots(h, &targets);
            if slots.is_empty() {
                continue;
            }
            pov_slots_map.insert(h.id.clone(), slots.clone());
            for slot in &slots {
                let Some(t) = targets.get(slot.target_idx) else { continue };
                if let Some(clone) = crate::record::pov_clone_for_slot(h, &t.player, slot.target_idx, slot) {
                    clones.push(clone);
                }
            }
        }
    }
    let two_active = two_pov && !clones.is_empty();
    let mut extras = String::new();
    if silent {
        extras.push_str(", тихая запись");
    }
    if effects {
        extras.push_str(", эффекты");
    }
    if killfeed {
        extras.push_str(", киллфид");
    }
    let prepare = if two_active {
        format!(
            "Готовлю нарезку: {} клип(ов), 2 POV: {} (split-screen), качество — {}{}",
            selected.len(),
            clones.len(),
            crate::record::quality_label(q),
            extras
        )
    } else {
        format!("Готовлю нарезку: {} клип(ов), качество — {}{}", selected.len(), crate::record::quality_label(q), extras)
    };
    progress(0.02, "prepare", &prepare);

    // 1) основной POV (+ опционально совмещаем его кодирование с записью POV жертв)
    let main_span = if two_active { 0.44 } else { 0.90 };
    let progress_main = |frac: f64, stage: &str, msg: &str| {
        if two_active {
            if let Some(rest) = msg.strip_prefix("Готово: ") {
                // основной POV готов: сразу показываем клип в «Готовых клипах» (позже заменится на «· 2 POV»)
                progress(0.03 + main_span * frac, stage, &format!("Готово: {} · POV готов", rest));
                return;
            }
        }
        progress(0.03 + main_span * frac, stage, msg);
    };
    let progress_cl = |frac: f64, stage: &str, msg: &str| {
        let m = if let Some(rest) = msg.strip_prefix("Готово: ") {
            format!("2 POV записан: {}", rest)
        } else {
            msg.replace("Пишу POV", "Пишу POV противника")
        };
        progress(0.48 + 0.40 * frac, stage, &m);
    };
    let accel = crate::paths::accel_settings();
    let overlap = two_active && accel.overlap_encode;
    let mut clone_early: Option<Vec<ClipResult>> = None;
    let mut results: Vec<ClipResult>;
    if overlap {
        // сначала пишем тейки основного POV, затем кодируем его в фоне, пока CS2 записывает POV жертв
        let pending_main = crate::record::record_takes_only(analysis, &selected, &out_dir, &|f, s, m| progress_main(f * 0.45, s, m), false, kf.enabled)?;
        let parallel_clones = accel.parallel_pov;
        let (main_res, clone_res) = std::thread::scope(|scope| {
            let enc = scope.spawn(|| {
                crate::record::encode_pending_sessions(
                    &selected,
                    pending_main,
                    &out_dir,
                    q,
                    &|f, s, m| progress_main(0.45 + f * 0.55, s, m),
                    effects,
                    false,
                    true,
                    &kf,
                )
            });
            let cl = crate::record::record_highlights(analysis, &clones, &out_dir, q, &progress_cl, false, effects, true, parallel_clones, &kf);
            let mr = enc.join().unwrap_or_else(|_| Err("Поток кодирования основного POV упал".into()));
            (mr, cl)
        });
        results = main_res?;
        clone_early = Some(match clone_res {
            Ok(v) => v,
            Err(e) => {
                progress(0.88, "encode", &format!("2 POV: не удалось записать POV противников ({}). Оставляю обычные клипы.", e.chars().take(120).collect::<String>()));
                Vec::new()
            }
        });
    } else {
        results = crate::record::record_highlights(analysis, &selected, &out_dir, q, &progress_main, true, effects, false, false, &kf)?;
    }
    // если не записался ни один клип — не создаём пустой отчёт/матч в библиотеке, возвращаем понятную ошибку
    if results.iter().all(|r| r.status == "error" || r.file.is_none()) {
        if let Some(crl) = &clone_early {
            for cr in crl {
                if let Some(f) = cr.file.as_ref() {
                    let p = out_dir.join(f);
                    let _ = std::fs::remove_file(&p);
                    if let Some(parent) = p.parent() {
                        let _ = std::fs::remove_dir(parent);
                    }
                }
            }
        }
        let first_err = results.iter().find_map(|r| r.error.clone()).unwrap_or_else(|| "запись не удалась".into());
        return Err(format!("Клипы не записались: {}", first_err));
    }

    // 2) POV противников (по проходу на каждую жертву) + склейка split-screen дуэлей
    if two_active {
        // временные POV жертв кодируем быстрым промежуточным кодеком (CRF 10), финальное качество — в compose/duel
        let clone_results = match clone_early {
            Some(v) => v,
            None => {
                progress(0.48, "record", &format!("2 POV: записываю взгляды противников ({} проход(ов))…", clones.len()));
                match crate::record::record_highlights(analysis, &clones, &out_dir, q, &progress_cl, false, effects, true, accel.parallel_pov, &kf) {
                    Ok(v) => v,
                    Err(e) => {
                        progress(0.88, "encode", &format!("2 POV: не удалось записать POV противников ({}). Оставляю обычные клипы.", e.chars().take(120).collect::<String>()));
                        Vec::new()
                    }
                }
            }
        };
        let mut dueled: std::collections::HashSet<String> = std::collections::HashSet::new();
        if !clone_results.is_empty() {
            let clone_by_id: std::collections::HashMap<&str, &ClipResult> = clone_results.iter().map(|r| (r.id.as_str(), r)).collect();
            let mut manifest = read_manifest(&out_dir);
            let duel_total = pov_slots_map.len().max(1) as f64;
            let mut done_duels = 0usize;
            for r in results.iter_mut() {
                let Some(slots) = pov_slots_map.get(&r.id) else { continue };
                if r.status == "error" || r.file.is_none() {
                    continue;
                }
                let Some(h) = selected.iter().find(|x| x.id == r.id) else { continue };
                let main_rel_orig = r.file.as_ref().unwrap().clone();
                let main_abs = out_dir.join(&main_rel_orig);
                let main_duration = r.duration.unwrap_or(h.duration);
                // все окна жертв должны быть записаны; если хоть одно не удалось — откат к обычному клипу
                let mut clips: Vec<(PathBuf, crate::record::PovSlot)> = vec![];
                let mut all_ok = true;
                for slot in slots {
                    let cid = format!("{}__pov2_{}", h.id, slot.target_idx);
                    let Some(cr) = clone_by_id.get(cid.as_str()) else { all_ok = false; break };
                    if cr.status == "error" || cr.file.is_none() {
                        all_ok = false;
                        break;
                    }
                    let p = out_dir.join(cr.file.as_ref().unwrap());
                    if !p.is_file() {
                        all_ok = false;
                        break;
                    }
                    clips.push((p, slot.clone()));
                }
                if !all_ok || clips.is_empty() {
                    progress(0.90, "encode", &format!("2 POV не записался для раунда {}, оставляю обычный клип", h.round));
                } else {
                    let rel_duel = {
                        let f = main_rel_orig.replace('\\', "/");
                        match f.rsplit_once('/') {
                            Some((d, n)) => format!("{}/{}_2pov.mp4", d, n.strip_suffix(".mp4").unwrap_or(n)),
                            None => format!("{}_2pov.mp4", f.strip_suffix(".mp4").unwrap_or(&f)),
                        }
                    };
                    // правый POV-поток (жертвы по килам) сохраняем как <файл>_pov2.mp4
                    let pov2_rel = match main_rel_orig.replace('\\', "/").rsplit_once('/') {
                        Some((d, n)) => format!("{}/{}_pov2.mp4", d, n.strip_suffix(".mp4").unwrap_or(n)),
                        None => format!("{}_pov2.mp4", main_rel_orig.replace('\\', "/").strip_suffix(".mp4").unwrap_or(&main_rel_orig)),
                    };
                    let duel_abs = out_dir.join(&rel_duel);
                    let pov2_dest = out_dir.join(&pov2_rel);
                    let kru = kind_ru(&h.kind);
                    let n_clips = clips.len();
                    let right: Vec<crate::duel_render::DuelSide> = clips
                        .iter()
                        .enumerate()
                        .map(|(i, (_, slot))| {
                            let sub = if h.kind == "FUNNY" {
                                "убийца".to_string()
                            } else if n_clips > 1 {
                                format!("жертва {}-го кила", slot.kill_no)
                            } else if h.kills.len() > 1 {
                                "жертва последнего кила".to_string()
                            } else {
                                "жертва кила".to_string()
                            };
                            let (level, elo) = crate::duel_render::faceit_stats(&kf.faceit, &slot.player.steamid);
                            crate::duel_render::DuelSide {
                                name: slot.player.name.clone(),
                                sub,
                                until: if i + 1 == n_clips { None } else { slot.end },
                                level,
                                elo,
                            }
                        })
                        .collect();
                    let last_slot = &clips.last().unwrap().1;
                    let last_death = if last_slot.end.is_some() { last_slot.death } else { None };
                    let (player_level, player_elo) = crate::duel_render::faceit_stats(&kf.faceit, &h.steamid);
                    let spec = crate::duel_render::DuelSpec {
                        map: analysis.meta.map.clone(),
                        round: h.round,
                        kind: h.kind.clone(),
                        player: h.player.clone(),
                        player_level,
                        player_elo,
                        right,
                        timeline: crate::duel_render::timeline_kills(h),
                        last_death,
                        clutch: h.clutch,
                        duration: main_duration,
                        score_ct: analysis.meta.score.ct,
                        score_t: analysis.meta.score.t,
                        rounds: analysis.meta.rounds,
                        extra_chip: crate::duel_render::score_chip(h),
                    };
                    // временные клипы жертв записаны с локальным временем от 0 до длительности окна:
                    // для склейки обрезаем каждый до (end - start), а метки/заморозка остаются в общем таймлайне
                    let norm_slots: Vec<crate::record::PovSlot> = clips
                        .iter()
                        .map(|(_, s)| crate::record::PovSlot {
                            player: s.player.clone(),
                            target_idx: s.target_idx,
                            kill_no: s.kill_no,
                            start: 0.0,
                            end: s.end.map(|e| (e - s.start).max(0.02)),
                            death: s.death,
                        })
                        .collect();
                    let inputs_ref: Vec<(&Path, &crate::record::PovSlot)> = clips
                        .iter()
                        .zip(norm_slots.iter())
                        .map(|((p, _), ns)| (p.as_path(), ns))
                        .collect();
                    let duel_res = match crate::record::compose_pov_sequence(&inputs_ref, &pov2_dest, main_duration, q, Some((h, &kf))) {
                        Ok(()) => crate::record::make_duel(&main_abs, &pov2_dest, &duel_abs, q, &spec),
                        Err(e) => Err(e),
                    };
                    match duel_res {
                        Ok(dur) => {
                            r.file = Some(rel_duel);
                            if dur.is_some() {
                                r.duration = dur;
                            }
                            r.size_mb = round1(std::fs::metadata(&duel_abs).map(|m| m.len() as f64 / 1048576.0).unwrap_or(0.0));
                            r.pov1_file = Some(main_rel_orig.clone());
                            r.duel_layout = Some("arena_glass".to_string());
                            r.duel_dead_at = last_death;
                            if pov2_dest.is_file() {
                                r.pov2_file = Some(pov2_rel);
                                r.pov2_player = Some(if n_clips > 1 { "жертвы по килам".to_string() } else { clips[0].1.player.name.clone() });
                            } else {
                                r.pov2_file = None;
                                r.pov2_player = None;
                            }
                            if r.status == "warn" {
                                r.status = "ok".into();
                            }
                            manifest.insert(r.id.clone(), r.clone());
                            dueled.insert(r.id.clone());
                            done_duels += 1;
                            progress(
                                0.88 + 0.05 * (done_duels as f64 / duel_total).min(1.0),
                                "encode",
                                &format!("Готово: {} · {} · раунд {} · 2 POV", h.kind, h.player, h.round),
                            );
                        }
                        Err(e) => {
                            let _ = std::fs::remove_file(&pov2_dest);
                            let _ = std::fs::remove_file(&duel_abs);
                            progress(0.90, "encode", &format!("2 POV не склеился ({}), оставляю обычный клип", e.chars().take(80).collect::<String>()));
                        }
                    }
                }
                // временные клипы жертв больше не нужны
                for slot in slots {
                    let cid = format!("{}__pov2_{}", h.id, slot.target_idx);
                    if let Some(cr) = clone_by_id.get(cid.as_str()) {
                        if let Some(f) = cr.file.as_ref() {
                            let p = out_dir.join(f);
                            let _ = std::fs::remove_file(&p);
                            if let Some(parent) = p.parent() {
                                let _ = std::fs::remove_dir(parent);
                            }
                        }
                    }
                }
            }
            let _ = std::fs::write(out_dir.join("manifest.json"), serde_json::to_string_pretty(&manifest).unwrap_or_else(|_| "{}".into()));
        }
        // клипы без дуэли (не нашёлся противник / ошибка склейки) отмечаем готовыми как обычно
        for r in &results {
            if r.status != "error" && r.file.is_some() && !dueled.contains(&r.id) {
                progress(0.93, "encode", &format!("Готово: {} · {} · раунд {}", kind_ru(&r.kind), r.player, r.round));
            }
        }
    }

    progress(0.94, "report", "Обновляю библиотеку…");
    let manifest = read_manifest(&out_dir);
    let clips_for_report: BTreeMap<String, ClipResult> = manifest.into_iter().collect();
    cleanup_obsolete_clip_files(&out_dir, &old_selected, &clips_for_report);
    write_highlights_json(analysis, None, &out_root_abs, &clips_for_report, None, &slug)?;

    let entry = match_entry(&slug, &out_dir, analysis, players, demo_name);
    crate::library::upsert_match(&out_root_abs, &entry)?;
    // на всякий случай держим библиотеку в памяти (для порядка)
    let _ = load_library(&out_root_abs);

    if cleanup {
        crate::demo::cleanup_work_caches();
    }
    progress(1.0, "done", "Готово");
    Ok(JobResult { slug, out_dir, results, entry })
}

/// Пересобрать highlights.json и библиотеку после удаления клипа из папки матча.
/// Возвращает None, если клипов не осталось (матч удаляется из библиотеки и с диска).
pub fn rebuild_match_after_change(out_root_abs: &Path, slug: &str, analysis: &Analysis, demo_name: &str) -> Result<Option<LibraryMatch>, String> {
    let out_dir = out_root_abs.join(slug);
    let manifest = read_manifest(&out_dir);
    if manifest.is_empty() {
        let _ = crate::library::delete_match(out_root_abs, slug);
        return Ok(None);
    }
    let _ = std::fs::write(out_dir.join("manifest.json"), serde_json::to_string_pretty(&manifest).unwrap_or_else(|_| "{}".into()));
    let clips: BTreeMap<String, ClipResult> = manifest.into_iter().collect();
    write_highlights_json(analysis, None, out_root_abs, &clips, None, slug)?;
    let entry = match_entry(slug, &out_dir, analysis, &[], demo_name);
    crate::library::upsert_match(out_root_abs, &entry)?;
    Ok(Some(entry))
}

#[cfg(test)]
mod recut_cleanup_tests {
    use super::*;

    fn clip(id: &str, rank: i64, player: &str, file: Option<&str>, pov1: Option<&str>, pov2: Option<&str>) -> ClipResult {
        ClipResult {
            id: id.into(),
            rank,
            player: player.into(),
            round: 7,
            kind: "3K".into(),
            file: file.map(|s| s.to_string()),
            duration: Some(10.0),
            expected_duration: 10.0,
            size_mb: 1.0,
            status: "ok".into(),
            cut_seconds: 0.0,
            segments: 1,
            error: None,
            pov1_file: pov1.map(|s| s.to_string()),
            pov2_file: pov2.map(|s| s.to_string()),
            pov2_player: None,
            duel_layout: None,
            duel_dead_at: None,
        }
    }

    fn touch(dir: &Path, rel: &str) {
        let p = dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, b"x").unwrap();
    }

    #[test]
    fn recut_single_removes_old_rank_file_and_keeps_new() {
        let dir = std::env::temp_dir().join(format!("hltc_recut_clean1_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        touch(&dir, "s1mple/03_r7_a.mp4");
        touch(&dir, "s1mple/01_r7_a.mp4");
        touch(&dir, "s1mple/05_r8_other.mp4");
        let old = clip("r7_a", 3, "s1mple", Some("s1mple/03_r7_a.mp4"), None, None);
        let new = clip("r7_a", 1, "s1mple", Some("s1mple/01_r7_a.mp4"), None, None);
        let mut manifest = BTreeMap::new();
        manifest.insert(new.id.clone(), new);
        cleanup_obsolete_clip_files(&dir, &[old], &manifest);
        assert!(!dir.join("s1mple/03_r7_a.mp4").exists());
        assert!(dir.join("s1mple/01_r7_a.mp4").exists());
        assert!(dir.join("s1mple/05_r8_other.mp4").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn recut_2pov_to_single_removes_duel_and_opponent_pov() {
        let dir = std::env::temp_dir().join(format!("hltc_recut_clean2_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        touch(&dir, "s1mple/01_r7_a.mp4");
        touch(&dir, "s1mple/01_r7_a_2pov.mp4");
        touch(&dir, "s1mple/01_r7_a_pov2.mp4");
        let old = clip("r7_a", 1, "s1mple", Some("s1mple/01_r7_a_2pov.mp4"), Some("s1mple/01_r7_a.mp4"), Some("s1mple/01_r7_a_pov2.mp4"));
        let new = clip("r7_a", 1, "s1mple", Some("s1mple/01_r7_a.mp4"), None, None);
        let mut manifest = BTreeMap::new();
        manifest.insert(new.id.clone(), new);
        cleanup_obsolete_clip_files(&dir, &[old], &manifest);
        assert!(dir.join("s1mple/01_r7_a.mp4").exists());
        assert!(!dir.join("s1mple/01_r7_a_2pov.mp4").exists());
        assert!(!dir.join("s1mple/01_r7_a_pov2.mp4").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn recut_single_to_2pov_keeps_pov1_and_duel() {
        let dir = std::env::temp_dir().join(format!("hltc_recut_clean3_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        touch(&dir, "s1mple/01_r7_a.mp4");
        touch(&dir, "s1mple/01_r7_a_2pov.mp4");
        touch(&dir, "s1mple/01_r7_a_pov2.mp4");
        let old = clip("r7_a", 1, "s1mple", Some("s1mple/01_r7_a.mp4"), None, None);
        let new = clip("r7_a", 1, "s1mple", Some("s1mple/01_r7_a_2pov.mp4"), Some("s1mple/01_r7_a.mp4"), Some("s1mple/01_r7_a_pov2.mp4"));
        let mut manifest = BTreeMap::new();
        manifest.insert(new.id.clone(), new);
        cleanup_obsolete_clip_files(&dir, &[old], &manifest);
        assert!(dir.join("s1mple/01_r7_a.mp4").exists());
        assert!(dir.join("s1mple/01_r7_a_2pov.mp4").exists());
        assert!(dir.join("s1mple/01_r7_a_pov2.mp4").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
