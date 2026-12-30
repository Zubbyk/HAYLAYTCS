use std::fs::File;
use std::io::{BufReader, BufWriter, Read};
use std::path::{Component, Path, PathBuf};

use crate::paths;

const DEM_MAGIC: &[u8; 7] = b"PBDEMS2";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Compression {
    None,
    Zstd,
    Gzip,
    Bzip2,
}

pub fn sniff(path: &Path) -> Result<Compression, String> {
    let mut f = File::open(path).map_err(|e| format!("Не открыть файл {}: {}", path.display(), e))?;
    let mut head = [0u8; 8];
    let n = f.read(&mut head).map_err(|e| format!("Не прочитать файл: {}", e))?;
    if n >= 7 && &head[..7] == DEM_MAGIC {
        return Ok(Compression::None);
    }
    if n >= 4 && head[..4] == [0x28, 0xB5, 0x2F, 0xFD] {
        return Ok(Compression::Zstd);
    }
    if n >= 2 && head[..2] == [0x1F, 0x8B] {
        return Ok(Compression::Gzip);
    }
    if n >= 3 && &head[..3] == b"BZh" {
        return Ok(Compression::Bzip2);
    }
    Err(format!(
        "Не понимаю формат файла {}. Нужен .dem, .dem.zst, .dem.gz или .dem.bz2",
        path.file_name().unwrap_or_default().to_string_lossy()
    ))
}

fn decompress(src: &Path, dst: &Path, kind: Compression) -> Result<(), String> {
    let fi = File::open(src).map_err(|e| format!("Не открыть {}: {}", src.display(), e))?;
    let fo = File::create(dst).map_err(|e| format!("Не создать {}: {}", dst.display(), e))?;
    let res = match kind {
        Compression::Zstd => {
            let mut r = BufReader::new(fi);
            let mut w = BufWriter::new(fo);
            zstd::stream::copy_decode(&mut r, &mut w).map(|_| ()).map_err(|e| format!("zstd: {}", e))
        }
        Compression::Gzip => {
            let mut r = flate2::read::GzDecoder::new(BufReader::new(fi));
            let mut w = BufWriter::new(fo);
            std::io::copy(&mut r, &mut w).map(|_| ()).map_err(|e| format!("gzip: {}", e))
        }
        Compression::Bzip2 => {
            let mut r = bzip2::read::BzDecoder::new(BufReader::new(fi));
            let mut w = BufWriter::new(fo);
            std::io::copy(&mut r, &mut w).map(|_| ()).map_err(|e| format!("bzip2: {}", e))
        }
        Compression::None => Ok(()),
    };
    if let Err(e) = res {
        let _ = std::fs::remove_file(dst);
        return Err(e);
    }
    Ok(())
}

/// Вернуть путь к распакованному .dem. Сжатые файлы кэшируются в work/demos.
pub fn prepare_demo(src: &Path) -> Result<PathBuf, String> {
    let src = src.canonicalize().unwrap_or_else(|_| src.to_path_buf());
    if !src.exists() {
        return Err(format!("Демка не найдена: {}", src.display()));
    }
    let kind = sniff(&src)?;
    if kind == Compression::None {
        return Ok(src);
    }
    let mut raw_name = src.file_name().unwrap_or_default().to_string_lossy().to_string();
    let low = raw_name.to_lowercase();
    for ext in [".zst", ".gz", ".bz2"] {
        if low.ends_with(ext) {
            raw_name.truncate(raw_name.len() - ext.len());
            break;
        }
    }
    if !raw_name.to_lowercase().ends_with(".dem") {
        raw_name.push_str(".dem");
    }
    let cache = paths::demo_cache_dir();
    std::fs::create_dir_all(&cache).map_err(|e| format!("Не создать {}: {}", cache.display(), e))?;
    let cached = cache.join(&raw_name);
    if cached.exists() && sniff(&cached).ok() == Some(Compression::None) {
        return Ok(cached);
    }
    let tmp = cache.join(format!("{}.part", raw_name));
    decompress(&src, &tmp, kind)?;
    if sniff(&tmp).ok() != Some(Compression::None) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("После распаковки это не CS2 демка: {}", src.display()));
    }
    // сохраняем дату исходной демки (по ней именуется папка матча)
    if let Ok(meta) = std::fs::metadata(&src) {
        if let Ok(mtime) = meta.modified() {
            if let Ok(f) = std::fs::OpenOptions::new().write(true).open(&tmp) {
                let _ = f.set_modified(mtime);
            }
        }
    }
    std::fs::rename(&tmp, &cached).map_err(|e| format!("Не переименовать {}: {}", cached.display(), e))?;
    Ok(cached)
}

/// Дата демки в формате YYYY-MM-DD (по времени изменения файла демки).
pub fn demo_date(path: &Path) -> String {
    let mtime = std::fs::metadata(path).and_then(|m| m.modified()).ok();
    match mtime {
        Some(t) => {
            let dt: chrono::DateTime<chrono::Local> = t.into();
            dt.format("%Y-%m-%d").to_string()
        }
        None => chrono::Local::now().format("%Y-%m-%d").to_string(),
    }
}

/// Безопасное имя папки для ника игрока (разрешены кириллица, пробелы и т.п.).
pub fn safe_folder(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || c.is_control() { '_' } else { c })
        .collect();
    let trimmed = cleaned.trim().trim_end_matches(['.', ' ']).trim().to_string();
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        "player".to_string()
    } else {
        trimmed
    }
}

fn safe_dir_name(name: &str) -> String {
    let base = name.replace('\\', "/");
    let base = base.rsplit('/').next().unwrap_or("demo.dem");
    let mut out: String = base
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ' ' | '(' | ')') || !c.is_ascii() { c } else { '_' })
        .collect();
    if out.is_empty() {
        out = "demo.dem".to_string();
    }
    out
}

pub fn copy_safe(src: &Path) -> Result<String, String> {
    Ok(safe_dir_name(&src.file_name().unwrap_or_default().to_string_lossy()))
}

/// Удалить всё временное в work/ (демки, кэш, входящие), чтобы не занимать место.
pub fn cleanup_work_caches() {
    let work = paths::work_dir();
    for d in ["demos", "analysis", "incoming"] {
        let dir = work.join(d);
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() {
                    let _ = std::fs::remove_dir_all(&p);
                } else {
                    let _ = std::fs::remove_file(&p);
                }
            }
        }
    }
}

/// Проверить, что путь не выходит за пределы корня (для удаления/раздачи файлов).
pub fn is_inside(root: &Path, target: &Path) -> bool {
    let norm = |p: &Path| -> PathBuf {
        let mut out = PathBuf::new();
        for c in p.components() {
            match c {
                Component::CurDir => {}
                Component::ParentDir => {
                    out.pop();
                }
                other => out.push(other.as_os_str()),
            }
        }
        out
    };
    let r = norm(&root.canonicalize().unwrap_or_else(|_| root.to_path_buf()));
    let t = norm(&target.canonicalize().unwrap_or_else(|_| target.to_path_buf()));
    t.starts_with(&r)
}
