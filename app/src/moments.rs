use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::model::*;

/// Одна разобранная демка в базе моментов (хранится в <out_dir>\moments.json).
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct MomentDemo {
    pub slug: String,
    pub map: String,
    #[serde(default)]
    pub date: String,
    pub demo_name: String,
    #[serde(default)]
    pub src_path: String,
    /// Копия исходной демки в архиве приложения (<out_dir>\demos\<slug>\<файл>)
    #[serde(default)]
    pub archive_path: String,
    #[serde(default)]
    pub added_at: String,
    #[serde(default)]
    pub rounds: i64,
    pub score: Score,
    #[serde(default)]
    pub players: Vec<Player>,
    pub meta: Meta,
    pub highlights: Vec<Highlight>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct MomentsDb {
    #[serde(default)]
    pub demos: BTreeMap<String, MomentDemo>,
    /// "<slug>|<highlight_id>"
    #[serde(default)]
    pub favorites: Vec<String>,
    /// slug -> список скрытых (удалённых пользователем) id моментов
    #[serde(default)]
    pub hidden: BTreeMap<String, Vec<String>>,
}

pub fn db_path(out_root: &Path) -> PathBuf {
    out_root.join("moments.json")
}

pub fn save(out_root: &Path, db: &MomentsDb) -> Result<(), String> {
    std::fs::create_dir_all(out_root).map_err(|e| format!("Не создать {}: {}", out_root.display(), e))?;
    let txt = serde_json::to_string_pretty(db).map_err(|e| e.to_string())?;
    std::fs::write(db_path(out_root), txt).map_err(|e| format!("Не записать moments.json: {}", e))
}

fn date_from_slug(slug: &str) -> String {
    // ищем YYYY-MM-DD в любом месте slug (у папок-коллизий бывает суффикс _2, _3…)
    let chars: Vec<char> = slug.chars().collect();
    if chars.len() >= 10 {
        for i in 0..=chars.len() - 10 {
            let w = &chars[i..i + 10];
            let ok = w.iter().enumerate().all(|(j, c)| if j == 4 || j == 7 { *c == '-' } else { c.is_ascii_digit() });
            if ok {
                return w.iter().collect();
            }
        }
    }
    String::new()
}

/// Загрузить базу. При необходимости импортирует уже нарезанные матчи из library.json (их highlights.json),
/// чтобы экран «Все моменты» не был пустым после обновления.
pub fn load(out_root: &Path) -> MomentsDb {
    let mut db: MomentsDb = std::fs::read_to_string(db_path(out_root))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    let mut changed = false;
    if let Ok(text) = std::fs::read_to_string(out_root.join("library.json")) {
        if let Ok(lib) = serde_json::from_str::<Library>(&text) {
            for (slug, m) in &lib.matches {
                if db.demos.contains_key(slug) {
                    continue;
                }
                let hp = out_root.join(slug).join("highlights.json");
                let Ok(htxt) = std::fs::read_to_string(&hp) else { continue };
                let Ok(v) = serde_json::from_str::<serde_json::Value>(&htxt) else { continue };
                let meta: Option<Meta> = v.get("meta").and_then(|x| serde_json::from_value::<Meta>(x.clone()).ok());
                let highlights: Option<Vec<Highlight>> = v.get("highlights").and_then(|x| serde_json::from_value::<Vec<Highlight>>(x.clone()).ok());
                let (Some(meta), Some(highlights)) = (meta, highlights) else { continue };
                db.demos.insert(
                    slug.clone(),
                    MomentDemo {
                        slug: slug.clone(),
                        map: m.map.clone(),
                        date: date_from_slug(slug),
                        demo_name: m.demo_name.clone(),
                        src_path: String::new(),
                        archive_path: String::new(),
                        added_at: m.added_at.clone(),
                        rounds: m.rounds,
                        score: m.score.clone(),
                        players: meta.players.clone(),
                        meta,
                        highlights,
                    },
                );
                changed = true;
            }
        }
    }
    if changed {
        let _ = save(out_root, &db);
    }
    db
}

fn safe_slug(slug: &str) -> Option<&str> {
    if slug.is_empty() || slug.contains("..") || slug.contains('/') || slug.contains('\\') {
        None
    } else {
        Some(slug)
    }
}

/// Папка архива демок для матча: <out_dir>\demos\<slug>.
pub fn archive_dir_for(out_root: &Path, slug: &str) -> Option<PathBuf> {
    safe_slug(slug).map(|s| out_root.join("demos").join(s))
}

/// Сохранить копию исходной демки в архив приложения (на каждый матч — своя папка).
/// Возвращает путь к копии. Повторный вызов с тем же файлом не копирует заново.
pub fn archive_demo(out_root: &Path, slug: &str, src_path: &Path) -> Result<String, String> {
    let Some(slug) = safe_slug(slug) else { return Err("Некорректный идентификатор демки".into()) };
    let meta = std::fs::metadata(src_path).map_err(|e| format!("Демка недоступна ({}): {}", src_path.display(), e))?;
    if !meta.is_file() || meta.len() == 0 {
        return Err("Файл демки пуст или не является файлом".into());
    }
    let fname = src_path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "demo.dem".to_string());
    let fname = crate::demo::safe_folder(&fname);
    let dir = out_root.join("demos").join(slug);
    let dest = dir.join(&fname);
    // исходник уже и есть архивный файл — не копируем сам в себя
    if let (Ok(a), Ok(b)) = (src_path.canonicalize(), dest.canonicalize()) {
        if a == b {
            return Ok(dest.to_string_lossy().to_string());
        }
    }
    if let Ok(md) = std::fs::metadata(&dest) {
        if md.is_file() && md.len() == meta.len() {
            return Ok(dest.to_string_lossy().to_string());
        }
    }
    std::fs::create_dir_all(&dir).map_err(|e| format!("Не создать {}: {}", dir.display(), e))?;
    let tmp = dir.join(format!("{}.part", fname));
    let _ = std::fs::remove_file(&tmp);
    std::fs::copy(src_path, &tmp).map_err(|e| format!("Не скопировать демку в архив: {}", e))?;
    let _ = std::fs::remove_file(&dest);
    if let Err(e) = std::fs::rename(&tmp, &dest) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("Не сохранить демку в архив: {}", e));
    }
    Ok(dest.to_string_lossy().to_string())
}

/// Досоздать архивные копии для старых записей базы, у которых есть src_path, но ещё нет archive_path.
/// Если исходник уже удалён, но такая же демка (по имени файла) есть в архиве другого матча — копируем её.
/// Возвращает true, если база изменилась.
pub fn backfill_archives(out_root: &Path, db: &mut MomentsDb) -> bool {
    let mut changed = false;
    // 1) копии из исходных файлов, пока они ещё на месте
    for d in db.demos.values_mut() {
        let have = !d.archive_path.trim().is_empty() && Path::new(&d.archive_path).is_file();
        if have {
            continue;
        }
        let src = d.src_path.trim().to_string();
        if src.is_empty() {
            continue;
        }
        let srcp = PathBuf::from(&src);
        if !srcp.is_file() {
            continue;
        }
        if let Ok(p) = archive_demo(out_root, &d.slug, &srcp) {
            if d.archive_path != p {
                d.archive_path = p;
                changed = true;
            }
        }
    }
    // 2) исходник удалён, но тот же файл демки уже сохранён в архиве другого матча
    let known: Vec<(String, String)> = db
        .demos
        .values()
        .filter(|d| !d.archive_path.trim().is_empty() && Path::new(&d.archive_path).is_file())
        .map(|d| (d.demo_name.clone(), d.archive_path.clone()))
        .collect();
    for d in db.demos.values_mut() {
        let have = !d.archive_path.trim().is_empty() && Path::new(&d.archive_path).is_file();
        if have {
            continue;
        }
        let Some((_, src)) = known.iter().find(|(name, _)| !name.is_empty() && name == &d.demo_name) else {
            continue;
        };
        if let Ok(p) = archive_demo(out_root, &d.slug, Path::new(src)) {
            if d.archive_path != p {
                d.archive_path = p;
                changed = true;
            }
        }
    }
    changed
}

/// Удалить архивную копию демки (при «Убрать из базы»).
pub fn remove_archive(out_root: &Path, slug: &str) {
    if let Some(dir) = archive_dir_for(out_root, slug) {
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Запомнить разобранную демку в базе моментов (повторный анализ обновляет highlights, избранное/скрытые сохраняются).
/// Исходная демка при этом копируется в архив приложения.
pub fn register_demo(out_root: &Path, analysis: &Analysis, slug: &str, demo_name: &str, src_path: &str, date: &str) {
    let mut db = load(out_root);
    let old_archive = db
        .demos
        .get(slug)
        .map(|d| d.archive_path.clone())
        .filter(|p| !p.trim().is_empty() && Path::new(p).is_file())
        .unwrap_or_default();
    let archive_path = if !src_path.trim().is_empty() {
        match archive_demo(out_root, slug, Path::new(src_path)) {
            Ok(p) => p,
            Err(_) => old_archive,
        }
    } else {
        old_archive
    };
    let entry = MomentDemo {
        slug: slug.to_string(),
        map: analysis.meta.map.clone(),
        date: date.to_string(),
        demo_name: demo_name.to_string(),
        src_path: src_path.to_string(),
        archive_path,
        added_at: chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(),
        rounds: analysis.meta.rounds,
        score: analysis.meta.score.clone(),
        players: analysis.meta.players.clone(),
        meta: analysis.meta.clone(),
        highlights: analysis.highlights.clone(),
    };
    db.demos.insert(slug.to_string(), entry);
    let _ = save(out_root, &db);
}

pub fn toggle_favorite(db: &mut MomentsDb, key: &str) -> bool {
    if let Some(pos) = db.favorites.iter().position(|k| k == key) {
        db.favorites.remove(pos);
        false
    } else {
        db.favorites.push(key.to_string());
        true
    }
}

pub fn hide_moment(db: &mut MomentsDb, slug: &str, id: &str) {
    let list = db.hidden.entry(slug.to_string()).or_default();
    if !list.iter().any(|x| x == id) {
        list.push(id.to_string());
    }
    let key = format!("{}|{}", slug, id);
    db.favorites.retain(|k| k != &key);
}

pub fn remove_demo(db: &mut MomentsDb, slug: &str) {
    db.demos.remove(slug);
    db.hidden.remove(slug);
    let prefix = format!("{}|", slug);
    db.favorites.retain(|k| !k.starts_with(&prefix));
}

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

fn safe_slug_dir(out_root: &Path, slug: &str) -> Option<PathBuf> {
    let s = slug.trim();
    if s.is_empty() || s == "demos" || s.contains("..") || s.contains('/') || s.contains('\\') {
        return None;
    }
    let p = out_root.join(s);
    if crate::demo::is_inside(out_root, &p) { Some(p) } else { None }
}

pub struct PurgeStats {
    pub deleted_slugs: Vec<String>,
    pub deleted_folders: usize,
    pub deleted_mb: f64,
}

/// Полное удаление матча: папка с клипами, запись в библиотеке, все записи в базе моментов
/// с тем же demo_name (включая дубли) и архивные копии демок. Используется и из «Все матчи»,
/// и из «Все моменты», чтобы после удаления матч исчезал везде.
pub fn purge_match(out_root: &Path, slug: &str) -> Result<PurgeStats, String> {
    let slug = slug.trim();
    if slug.is_empty() {
        return Err("Не указан матч".into());
    }
    if slug == "demos" || slug.contains("..") || slug.contains('/') || slug.contains('\\') {
        return Err("Некорректный идентификатор матча".into());
    }
    if !out_root.exists() {
        return Err("Папка хайлайтов не найдена".into());
    }
    let db = load(out_root);
    let mut lib_raw: Library = std::fs::read_to_string(out_root.join("library.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    let mut names: std::collections::HashSet<String> = Default::default();
    if let Some(d) = db.demos.get(slug) {
        if !d.demo_name.trim().is_empty() {
            names.insert(d.demo_name.trim().to_string());
        }
    }
    if let Some(m) = lib_raw.matches.get(slug) {
        if !m.demo_name.trim().is_empty() {
            names.insert(m.demo_name.trim().to_string());
        }
    }
    let demo_slugs: Vec<String> = db
        .demos
        .iter()
        .filter(|(k, d)| k.as_str() == slug || (!d.demo_name.trim().is_empty() && names.contains(d.demo_name.trim())))
        .map(|(k, _)| k.clone())
        .collect();
    let lib_slugs: Vec<String> = lib_raw
        .matches
        .iter()
        .filter(|(k, m)| {
            k.as_str() == slug
                || demo_slugs.iter().any(|s| s == *k)
                || (!m.demo_name.trim().is_empty() && names.contains(m.demo_name.trim()))
        })
        .map(|(k, _)| k.clone())
        .collect();
    let mut all_slugs: Vec<String> = vec![slug.to_string()];
    for s in demo_slugs.iter().chain(lib_slugs.iter()) {
        if !all_slugs.contains(s) {
            all_slugs.push(s.clone());
        }
    }
    let mut deleted_folders = 0usize;
    let mut deleted_bytes = 0u64;
    for s in &all_slugs {
        if let Some(dir) = safe_slug_dir(out_root, s) {
            if dir.exists() {
                deleted_bytes += dir_size(&dir);
                if std::fs::remove_dir_all(&dir).is_err() && dir.exists() {
                    return Err(format!("Не удалить папку {} — возможно, файлы открыты в плеере или проводнике", dir.display()));
                }
                deleted_folders += 1;
            }
        }
        remove_archive(out_root, s);
    }
    // библиотека: убираем запись по slug и все записи с тем же demo_name
    let keys: Vec<String> = lib_raw.matches.keys().cloned().collect();
    for k in keys {
        let remove = k == slug
            || all_slugs.contains(&k)
            || lib_raw.matches.get(&k).map(|m| !m.demo_name.trim().is_empty() && names.contains(m.demo_name.trim())).unwrap_or(false);
        if remove {
            lib_raw.matches.remove(&k);
        }
    }
    // заодно вычищаем из library.json записи, чьих папок уже нет на диске
    lib_raw.matches.retain(|k, _| out_root.join(k).exists() && !all_slugs.contains(k));
    crate::library::save_library(out_root, &lib_raw)?;
    // база моментов: убираем все связанные записи (включая дубли этой же демки)
    let mut db2 = db;
    for s in &demo_slugs {
        remove_demo(&mut db2, s);
    }
    save(out_root, &db2)?;
    Ok(PurgeStats {
        deleted_slugs: all_slugs,
        deleted_folders,
        deleted_mb: (deleted_bytes as f64 / 1048576.0 * 10.0).round() / 10.0,
    })
}

/// Убрать «призрачные» записи: нет папки с клипами, нет архива и нет исходника — демку уже не открыть.
pub fn prune_orphan_demos(out_root: &Path, db: &mut MomentsDb, lib: &Library) -> bool {
    let mut remove: Vec<String> = vec![];
    for (slug, d) in &db.demos {
        let folder_exists = out_root.join(slug).exists()
            || (!d.demo_name.trim().is_empty()
                && lib.matches.values().any(|m| m.demo_name == d.demo_name && out_root.join(&m.slug).exists()));
        let archive_exists = !d.archive_path.trim().is_empty() && Path::new(d.archive_path.trim()).is_file();
        let src_exists = !d.src_path.trim().is_empty() && Path::new(d.src_path.trim()).is_file();
        if !folder_exists && !archive_exists && !src_exists {
            remove.push(slug.clone());
        }
    }
    if remove.is_empty() {
        return false;
    }
    for s in &remove {
        remove_demo(db, s);
        remove_archive(out_root, s);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn date_from_slug_parses_tail() {
        assert_eq!(date_from_slug("de_mirage_2026-12-28"), "2026-12-28");
        assert_eq!(date_from_slug("de_mirage_2026-12-28_2"), "2026-12-28");
        assert_eq!(date_from_slug("short"), "");
        assert_eq!(date_from_slug("de_mirage_2026-12-xx"), "");
    }

    #[test]
    fn favorite_toggle_and_cleanup_on_delete() {
        let mut db = MomentsDb::default();
        assert!(toggle_favorite(&mut db, "a|m1"));
        assert!(toggle_favorite(&mut db, "b|m2"));
        assert!(!toggle_favorite(&mut db, "a|m1"));
        assert!(toggle_favorite(&mut db, "a|m1"));
        hide_moment(&mut db, "a", "m1");
        assert!(db.hidden["a"].contains(&"m1".to_string()));
        assert!(!db.favorites.iter().any(|k| k == "a|m1"));
        assert!(db.favorites.iter().any(|k| k == "b|m2"));
        remove_demo(&mut db, "b");
        assert!(db.favorites.is_empty());
        assert!(db.hidden.contains_key("a"));
        assert!(!db.hidden.contains_key("b"));
    }
}

#[cfg(test)]
mod archive_tests {
    use super::*;

    #[test]
    fn archive_demo_and_backfill_work() {
        let dir = std::env::temp_dir().join(format!("hltc_arch_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("match.dem.zst");
        let payload: Vec<u8> = (0..4096u32).map(|i| (i % 251) as u8).collect();
        std::fs::write(&src, &payload).unwrap();
        let out = dir.join("Highlights");
        std::fs::create_dir_all(&out).unwrap();
        let slug = "de_test_2026-12-29";
        let p = archive_demo(&out, slug, &src).unwrap();
        assert!(Path::new(&p).is_file());
        assert!(p.contains("demos") && p.ends_with("match.dem.zst"));
        assert_eq!(std::fs::read(&p).unwrap(), payload);
        // повторно не копирует (тот же путь)
        assert_eq!(archive_demo(&out, slug, &src).unwrap(), p);

        let meta = Meta {
            demo: "match.dem.zst".into(),
            map: "de_test".into(),
            server: String::new(),
            tickrate: 64,
            rounds: 1,
            knife_round: false,
            score: Score::default(),
            total_kills: 0,
            rules: Rules { pre: 5.0, post: 3.5, cut_gap: 10.0, cut_after: 4.0, cut_before: 5.0 },
            players: vec![],
        };
        let mut db = MomentsDb::default();
        db.demos.insert(
            slug.to_string(),
            MomentDemo {
                slug: slug.to_string(),
                map: "de_test".into(),
                date: "2026-12-29".into(),
                demo_name: "match.dem.zst".into(),
                src_path: src.to_string_lossy().to_string(),
                archive_path: String::new(),
                added_at: String::new(),
                rounds: 1,
                score: Score::default(),
                players: vec![],
                meta,
                highlights: vec![],
            },
        );
        assert!(backfill_archives(&out, &mut db));
        assert_eq!(db.demos[slug].archive_path, p);
        // оригинал удалён — архив остался, backfill ничего не ломает
        std::fs::remove_file(&src).unwrap();
        assert!(!backfill_archives(&out, &mut db));
        assert!(Path::new(&db.demos[slug].archive_path).is_file());
        // дубль матча с тем же файлом демки без src_path получает свою копию из архива
        let slug2 = "de_test_2026-12-29_2";
        let mut dup = db.demos[slug].clone();
        dup.slug = slug2.to_string();
        dup.src_path = String::new();
        dup.archive_path = String::new();
        db.demos.insert(slug2.to_string(), dup);
        assert!(backfill_archives(&out, &mut db));
        let p2 = db.demos[slug2].archive_path.clone();
        assert!(p2.contains(slug2) && p2 != p && Path::new(&p2).is_file());
        assert_eq!(std::fs::read(&p2).unwrap(), payload);
        remove_archive(&out, slug2);
        // «Убрать из базы» чистит архивную папку
        remove_archive(&out, slug);
        assert!(!archive_dir_for(&out, slug).unwrap().exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn test_demo(slug: &str, demo_name: &str, archive: &str, src: &str) -> MomentDemo {
        MomentDemo {
            slug: slug.to_string(),
            map: "de_test".into(),
            date: "2026-12-29".into(),
            demo_name: demo_name.to_string(),
            src_path: src.to_string(),
            archive_path: archive.to_string(),
            added_at: "2026-12-29T20:00:00".into(),
            rounds: 1,
            score: Score::default(),
            players: vec![],
            meta: Meta {
                demo: demo_name.into(),
                map: "de_test".into(),
                server: String::new(),
                tickrate: 64,
                rounds: 1,
                knife_round: false,
                score: Score::default(),
                total_kills: 0,
                rules: Rules { pre: 5.0, post: 3.5, cut_gap: 10.0, cut_after: 4.0, cut_before: 5.0 },
                players: vec![],
            },
            highlights: vec![],
        }
    }

    #[test]
    fn purge_match_deletes_folders_archives_demos_duplicates_and_library() {
        let dir = std::env::temp_dir().join(format!("hltc_purge_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let out = dir.join("Highlights");
        std::fs::create_dir_all(&out).unwrap();
        let src = dir.join("match.dem.zst");
        std::fs::write(&src, b"demo-bytes").unwrap();
        let demo_name = "match.dem.zst";
        let s1 = "de_test_2026-12-29";
        let s2 = "de_test_2026-12-29_2";
        let a1 = archive_demo(&out, s1, &src).unwrap();
        let a2 = archive_demo(&out, s2, &src).unwrap();
        // клип-папки матчей
        std::fs::create_dir_all(out.join(s1).join("antkvasens")).unwrap();
        std::fs::write(out.join(s1).join("antkvasens").join("01_clip.mp4"), b"clip").unwrap();
        std::fs::create_dir_all(out.join(s2)).unwrap();
        std::fs::write(out.join(s2).join("other.mp4"), b"clip2").unwrap();
        // library.json с записью матча
        let lib_json = serde_json::json!({
            "matches": {
                s2: {
                    "slug": s2, "map": "de_test", "server": "", "rounds": 1,
                    "score": {"CT": 0, "T": 0}, "demo_name": demo_name, "added_at": "2026-12-29T20:01:00",
                    "players": [], "clips": [], "clips_count": 0, "total_mb": 0.0, "highlights_total": 0
                }
            }
        });
        std::fs::write(out.join("library.json"), serde_json::to_string(&lib_json).unwrap()).unwrap();
        // база моментов с двумя дублями одной демки + избранным
        let mut db = MomentsDb::default();
        db.demos.insert(s1.to_string(), test_demo(s1, demo_name, &a1, ""));
        db.demos.insert(s2.to_string(), test_demo(s2, demo_name, &a2, ""));
        db.favorites.push(format!("{}|h1", s1));
        db.favorites.push(format!("{}|h2", s2));
        save(&out, &db).unwrap();
        // третий «призрачный» матч без папки/архива/исходника
        let ghost = "de_ghost_2026-12-28";
        db.demos.insert(ghost.to_string(), test_demo(ghost, "ghost.dem.zst", "", ""));
        save(&out, &db).unwrap();

        assert!(purge_match(&out, "../outside").is_err(), "path traversal must be rejected");
        assert!(purge_match(&out, "demos").is_err(), "demos root must be rejected");
        let stats = purge_match(&out, s2).unwrap();
        assert!(stats.deleted_folders >= 2, "folders: {}", stats.deleted_folders);
        assert!(!out.join(s1).exists() && !out.join(s2).exists(), "clip folders must be removed");
        assert!(!archive_dir_for(&out, s1).unwrap().exists() && !archive_dir_for(&out, s2).unwrap().exists(), "archives must be removed");
        let after = load(&out);
        assert!(!after.demos.contains_key(s1) && !after.demos.contains_key(s2), "both duplicate demo records must be removed");
        assert!(after.favorites.is_empty(), "favorites of removed demos must be cleaned");
        let lib = crate::library::load_library(&out);
        assert!(lib.matches.is_empty(), "library entry must be removed");
        // призрачная запись вычищается prune_orphan_demos
        let mut after2 = after;
        assert!(prune_orphan_demos(&out, &mut after2, &lib));
        assert!(!after2.demos.contains_key(ghost));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
