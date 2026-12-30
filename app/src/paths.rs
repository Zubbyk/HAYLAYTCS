use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Once;

pub const ME_NAME: &str = "antkvasens";
pub const ME_STEAMID: &str = "76561199102689363";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

const DEFAULT_CS2: &str = r"E:\SteamLibrary\steamapps\common\Counter-Strike Global Offensive\game\bin\win64\cs2.exe";
const CS2_CANDIDATES: [&str; 3] = [
    DEFAULT_CS2,
    r"C:\Program Files (x86)\Steam\steamapps\common\Counter-Strike Global Offensive\game\bin\win64\cs2.exe",
    r"D:\SteamLibrary\steamapps\common\Counter-Strike Global Offensive\game\bin\win64\cs2.exe",
];

/// Корень приложения: папка, где лежат tools/hlae и work/.
/// В dev-режиме это корень проекта HAYLAYTCS (рядом с app/), в собранном виде — папка с exe.
pub fn app_root() -> PathBuf {
    if let Ok(r) = std::env::var("HLTC_ROOT") {
        let p = PathBuf::from(r);
        if !p.as_os_str().is_empty() {
            return p;
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        let dir = exe.parent().unwrap_or(Path::new(".")).to_path_buf();
        if dir.join("tools").join("hlae").join("HLAE.exe").exists() {
            return dir;
        }
        // exe в app/target/release → поднимаемся к корню проекта
        for anc in exe.ancestors().skip(1).take(6) {
            if anc.join("tools").join("hlae").join("HLAE.exe").exists() && anc.join("app").exists() {
                return anc.to_path_buf();
            }
        }
        if dir.join("app").join("Cargo.toml").exists() {
            return dir;
        }
    }
    if let Ok(md) = std::env::var("CARGO_MANIFEST_DIR") {
        let p = PathBuf::from(md);
        if let Some(parent) = p.parent() {
            return parent.to_path_buf();
        }
    }
    PathBuf::from(".")
}

pub fn work_dir() -> PathBuf {
    app_root().join("work")
}

pub fn demo_cache_dir() -> PathBuf {
    work_dir().join("demos")
}

pub fn hlae_dir() -> PathBuf {
    app_root().join("tools").join("hlae")
}

pub fn hlae_exe() -> PathBuf {
    hlae_dir().join("HLAE.exe")
}

pub fn hlae_hook() -> PathBuf {
    hlae_dir().join("x64").join("AfxHookSource2.dll")
}

pub fn ffmpeg_exe() -> PathBuf {
    hlae_dir().join("ffmpeg").join("bin").join("ffmpeg.exe")
}

pub fn ffprobe_exe() -> PathBuf {
    hlae_dir().join("ffmpeg").join("bin").join("ffprobe.exe")
}

/// Папка настроек приложения (%APPDATA%\pp.antkvasens.haylaytcs).
pub fn config_dir() -> PathBuf {
    if let Ok(appdata) = std::env::var("APPDATA") {
        if !appdata.trim().is_empty() {
            return PathBuf::from(appdata).join("pp.antkvasens.haylaytcs");
        }
    }
    work_dir()
}

pub fn settings_path() -> PathBuf {
    config_dir().join("settings.json")
}

pub fn read_settings() -> serde_json::Value {
    match std::fs::read_to_string(settings_path()) {
        Ok(t) => serde_json::from_str(&t).unwrap_or_else(|_| serde_json::json!({})),
        Err(_) => serde_json::json!({}),
    }
}

/// Сохранённая пользователем папка хайлайтов (пустая строка, если ещё не выбирал).
pub fn saved_out_dir() -> String {
    read_settings().get("out_dir").and_then(|v| v.as_str()).unwrap_or("").trim().to_string()
}

/// Первый запуск: пользователь ещё ни разу не выбирал папку сохранения.
pub fn needs_out_dir() -> bool {
    saved_out_dir().is_empty()
}

pub fn save_out_dir(dir: &str) -> Result<PathBuf, String> {
    let dir = dir.trim();
    if dir.is_empty() {
        return Err("Не выбрана папка для сохранения".into());
    }
    let p = PathBuf::from(dir);
    std::fs::create_dir_all(&p).map_err(|e| format!("Не создать {}: {}", p.display(), e))?;
    let cd = config_dir();
    std::fs::create_dir_all(&cd).map_err(|e| format!("Не создать {}: {}", cd.display(), e))?;
    let mut v = read_settings();
    if !v.is_object() {
        v = serde_json::json!({});
    }
    v["out_dir"] = serde_json::Value::String(p.to_string_lossy().to_string());
    std::fs::write(settings_path(), serde_json::to_string_pretty(&v).unwrap_or_default()).map_err(|e| format!("Не записать настройки: {}", e))?;
    Ok(p)
}

/// Настройки ускорения (сохраняются в settings.json рядом с out_dir).
#[derive(Clone, Copy, Debug, Default)]
pub struct AccelSettings {
    pub gpu_encode: bool,
    pub overlap_encode: bool,
    pub parallel_pov: bool,
    pub low_impact: bool,
}

fn setting_bool(v: &serde_json::Value, key: &str) -> bool {
    v.get(key).and_then(|x| x.as_bool()).unwrap_or(false)
}

pub fn accel_settings() -> AccelSettings {
    let v = read_settings();
    AccelSettings {
        gpu_encode: setting_bool(&v, "gpu_encode"),
        overlap_encode: setting_bool(&v, "overlap_encode"),
        parallel_pov: setting_bool(&v, "parallel_pov"),
        low_impact: setting_bool(&v, "low_impact"),
    }
}

pub fn save_accel_settings(s: &AccelSettings) -> Result<(), String> {
    let cd = config_dir();
    std::fs::create_dir_all(&cd).map_err(|e| format!("Не создать {}: {}", cd.display(), e))?;
    let mut v = read_settings();
    if !v.is_object() {
        v = serde_json::json!({});
    }
    v["gpu_encode"] = serde_json::Value::Bool(s.gpu_encode);
    v["overlap_encode"] = serde_json::Value::Bool(s.overlap_encode);
    v["parallel_pov"] = serde_json::Value::Bool(s.parallel_pov);
    v["low_impact"] = serde_json::Value::Bool(s.low_impact);
    std::fs::write(settings_path(), serde_json::to_string_pretty(&v).unwrap_or_default())
        .map_err(|e| format!("Не записать настройки: {}", e))?;
    LOW_IMPACT.store(s.low_impact, Ordering::Relaxed);
    Ok(())
}

/// Кастомный киллфид (плашка с ником/уровнем FACEIT) в клипах. По умолчанию включён.
pub fn killfeed_enabled() -> bool {
    let v = read_settings();
    v.get("killfeed").and_then(|x| x.as_bool()).unwrap_or(true)
}

pub fn save_killfeed(enabled: bool) -> Result<(), String> {
    let cd = config_dir();
    std::fs::create_dir_all(&cd).map_err(|e| format!("Не создать {}: {}", cd.display(), e))?;
    let mut v = read_settings();
    if !v.is_object() {
        v = serde_json::json!({});
    }
    v["killfeed"] = serde_json::Value::Bool(enabled);
    std::fs::write(settings_path(), serde_json::to_string_pretty(&v).unwrap_or_default())
        .map_err(|e| format!("Не записать настройки: {}", e))?;
    Ok(())
}

static LOW_IMPACT_INIT: Once = Once::new();
static LOW_IMPACT: AtomicBool = AtomicBool::new(false);

/// Включён ли щадящий режим (кэшируется в памяти, обновляется при сохранении настроек).
pub fn low_impact_active() -> bool {
    LOW_IMPACT_INIT.call_once(|| {
        LOW_IMPACT.store(accel_settings().low_impact, Ordering::Relaxed);
    });
    LOW_IMPACT.load(Ordering::Relaxed)
}

/// Папка, куда складываются клипы и библиотека: HLTC_OUT → выбор пользователя → E:\Highlights.
pub fn out_dir() -> PathBuf {
    if let Ok(v) = std::env::var("HLTC_OUT") {
        if !v.trim().is_empty() {
            return PathBuf::from(v);
        }
    }
    let saved = saved_out_dir();
    if !saved.is_empty() {
        return PathBuf::from(saved);
    }
    PathBuf::from(r"E:\Highlights")
}

pub fn find_cs2_exe() -> Result<PathBuf, String> {
    if let Ok(env) = std::env::var("CS2_EXE") {
        let p = PathBuf::from(env);
        if p.exists() {
            return Ok(p);
        }
    }
    for c in CS2_CANDIDATES {
        let p = PathBuf::from(c);
        if p.exists() {
            return Ok(p);
        }
    }
    Err("cs2.exe не найден. Укажи переменной окружения CS2_EXE путь к cs2.exe".to_string())
}

pub fn tools_ok() -> bool {
    hlae_exe().exists() && hlae_hook().exists() && ffmpeg_exe().exists() && ffprobe_exe().exists()
}
