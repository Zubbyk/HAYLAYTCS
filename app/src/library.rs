use std::path::Path;

use crate::model::*;

pub fn load_library(out_root: &Path) -> Library {
    let f = out_root.join("library.json");
    let Ok(text) = std::fs::read_to_string(&f) else { return Library::default() };
    let mut lib: Library = serde_json::from_str(&text).unwrap_or_default();
    lib.matches.retain(|k, _| out_root.join(k).exists());
    lib
}

pub fn save_library(out_root: &Path, lib: &Library) -> Result<(), String> {
    std::fs::create_dir_all(out_root).map_err(|e| format!("Не создать {}: {}", out_root.display(), e))?;
    let f = out_root.join("library.json");
    let text = serde_json::to_string_pretty(lib).map_err(|e| e.to_string())?;
    std::fs::write(&f, text).map_err(|e| format!("Не записать library.json: {}", e))
}

pub fn upsert_match(out_root: &Path, entry: &LibraryMatch) -> Result<(), String> {
    let mut lib = load_library(out_root);
    lib.matches.insert(entry.slug.clone(), entry.clone());
    save_library(out_root, &lib)
}

pub fn delete_match(out_root: &Path, slug: &str) -> bool {
    if slug.is_empty() || slug.contains("..") || slug.contains('/') || slug.contains('\\') {
        return false;
    }
    let target = out_root.join(slug);
    if !target.exists() || !crate::demo::is_inside(out_root, &target) {
        return false;
    }
    let _ = std::fs::remove_dir_all(&target);
    let mut lib = load_library(out_root);
    lib.matches.remove(slug);
    let _ = save_library(out_root, &lib);
    true
}
