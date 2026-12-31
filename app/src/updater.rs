//! Автообновление HAYLAYTCS из публичных GitHub Releases.
//!
//! Проверка идёт через `releases/latest` (без токенов и секретов в exe), установщик
//! `HAYLAYTCS-<версия>-Setup.exe` скачивается с GitHub, сверяется по SHA-256 с `SHA256SUMS.txt`
//! из того же релиза и запускается тихо (`/VERYSILENT`). После установки приложение
//! автоматически открывается заново.

use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const REPO: &str = "Zubbyk/HAYLAYTCS";
const DEFAULT_LATEST_URL: &str = "https://api.github.com/repos/Zubbyk/HAYLAYTCS/releases/latest";
const USER_AGENT: &str = "HAYLAYTCS-Updater";
const CHECKSUM_ASSET: &str = "SHA256SUMS.txt";
const MAX_INSTALLER_BYTES: u64 = 512 * 1024 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct UpdateInfo {
    /// Есть ли в релизе версия новее установленной.
    pub available: bool,
    pub current: String,
    pub latest: String,
    pub tag: String,
    pub name: String,
    /// Markdown-описание релиза с GitHub.
    pub notes: String,
    pub published_at: String,
    pub html_url: String,
    pub asset_name: String,
    pub asset_size: u64,
    pub asset_url: String,
    pub checksum_name: String,
    pub checksum_size: u64,
    pub checksum_url: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UpdateStatus {
    pub active: bool,
    /// idle | downloading | verifying | installing | error
    pub phase: String,
    pub progress: f64,
    pub downloaded: u64,
    pub total: u64,
    pub version: String,
    pub message: String,
    pub error: Option<String>,
}

impl Default for UpdateStatus {
    fn default() -> Self {
        Self {
            active: false,
            phase: "idle".into(),
            progress: 0.0,
            downloaded: 0,
            total: 0,
            version: String::new(),
            message: String::new(),
            error: None,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
struct GhAsset {
    #[serde(default)]
    name: String,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    browser_download_url: String,
}

#[derive(Debug, Clone, Deserialize)]
struct GhRelease {
    #[serde(default)]
    tag_name: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    published_at: String,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

fn status_cell() -> &'static Mutex<UpdateStatus> {
    static CELL: OnceLock<Mutex<UpdateStatus>> = OnceLock::new();
    CELL.get_or_init(|| Mutex::new(UpdateStatus::default()))
}

fn last_info_cell() -> &'static Mutex<Option<UpdateInfo>> {
    static CELL: OnceLock<Mutex<Option<UpdateInfo>>> = OnceLock::new();
    CELL.get_or_init(|| Mutex::new(None))
}

fn installing_flag() -> &'static AtomicBool {
    static FLAG: OnceLock<AtomicBool> = OnceLock::new();
    FLAG.get_or_init(|| AtomicBool::new(false))
}

pub fn status() -> UpdateStatus {
    status_cell().lock().map(|s| s.clone()).unwrap_or_default()
}

/// Идёт скачивание/проверка/запуск установщика обновления.
pub fn is_active() -> bool {
    installing_flag().load(Ordering::SeqCst)
}

fn set_status<F: FnOnce(&mut UpdateStatus)>(f: F) {
    if let Ok(mut guard) = status_cell().lock() {
        f(&mut guard);
    }
}

fn reset_status(version: &str, total: u64) {
    if let Ok(mut s) = status_cell().lock() {
        *s = UpdateStatus {
            active: true,
            phase: "downloading".into(),
            progress: 0.0,
            downloaded: 0,
            total,
            version: version.to_string(),
            message: "Скачиваю обновление…".into(),
            error: None,
        };
    }
}

fn set_error(message: String) {
    if let Ok(mut s) = status_cell().lock() {
        s.active = false;
        s.phase = "error".into();
        s.message = "Не удалось обновить".into();
        s.error = Some(message);
    }
}

pub fn current_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

pub fn latest_release_url() -> String {
    std::env::var("HLTC_UPDATE_API")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_LATEST_URL.to_string())
}

pub fn parse_version(text: &str) -> Result<Version, String> {
    let raw = text.trim().trim_start_matches(['v', 'V']);
    Version::parse(raw).map_err(|e| format!("некорректная версия «{}»: {}", text.trim(), e))
}

/// `2026-12-31T12:00:00Z` → `31.12.2026`; если формат другой — строка как есть.
pub fn format_date(iso: &str) -> String {
    let d = iso.get(0..10).unwrap_or("");
    if d.len() == 10 && d.as_bytes()[4] == b'-' && d.as_bytes()[7] == b'-' {
        format!("{}.{}.{}", &d[8..10], &d[5..7], &d[0..4])
    } else {
        iso.to_string()
    }
}

fn pick_setup_asset<'a>(assets: &'a [GhAsset], latest: &str) -> Option<&'a GhAsset> {
    let want = format!("HAYLAYTCS-{}-Setup.exe", latest);
    assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case(&want) && !a.browser_download_url.is_empty())
        .or_else(|| {
            assets.iter().find(|a| {
                a.name.to_ascii_lowercase().ends_with("-setup.exe") && !a.browser_download_url.is_empty()
            })
        })
}

fn pick_checksum_asset(assets: &[GhAsset]) -> Option<&GhAsset> {
    assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case(CHECKSUM_ASSET) && !a.browser_download_url.is_empty())
}

/// Собрать информацию об обновлении из ответа GitHub API `releases/latest`.
fn build_info_from_release(current: &str, rel: &GhRelease) -> Result<UpdateInfo, String> {
    let cur = parse_version(current)?;
    let tag = rel.tag_name.trim();
    let latest_ver = if tag.is_empty() {
        return Err("в ответе GitHub нет тега релиза".into());
    } else {
        parse_version(tag)?
    };
    let latest = latest_ver.to_string();
    let available = latest_ver > cur;
    let setup = pick_setup_asset(&rel.assets, &latest);
    let checksum = pick_checksum_asset(&rel.assets);
    let name = if rel.name.trim().is_empty() {
        format!("HAYLAYTCS {}", latest)
    } else {
        rel.name.trim().to_string()
    };
    Ok(UpdateInfo {
        available,
        current: cur.to_string(),
        latest,
        tag: tag.to_string(),
        name,
        notes: rel.body.clone(),
        published_at: format_date(&rel.published_at),
        html_url: rel.html_url.trim().to_string(),
        asset_name: setup.map(|a| a.name.clone()).unwrap_or_default(),
        asset_size: setup.map(|a| a.size).unwrap_or(0),
        asset_url: setup.map(|a| a.browser_download_url.clone()).unwrap_or_default(),
        checksum_name: checksum.map(|a| a.name.clone()).unwrap_or_default(),
        checksum_size: checksum.map(|a| a.size).unwrap_or(0),
        checksum_url: checksum.map(|a| a.browser_download_url.clone()).unwrap_or_default(),
    })
}

fn map_http_err(e: ureq::Error, what: &str) -> String {
    match e {
        ureq::Error::StatusCode(404) => format!("{}: релиз не найден на GitHub (404)", what),
        ureq::Error::StatusCode(403) | ureq::Error::StatusCode(429) => {
            format!("{}: GitHub временно ограничил запросы, попробуй чуть позже", what)
        }
        ureq::Error::StatusCode(code) => format!("{}: GitHub ответил кодом {}", what, code),
        ureq::Error::Timeout(_) => format!("{}: истекло время ожидания", what),
        other => format!("{}: {}", what, other),
    }
}

fn api_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(12)))
        .timeout_recv_response(Some(Duration::from_secs(15)))
        .timeout_global(Some(Duration::from_secs(25)))
        .build()
        .into()
}

fn download_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_response(Some(Duration::from_secs(25)))
        .timeout_per_read(Some(Duration::from_secs(60)))
        .build()
        .into()
}

fn fetch_text(agent: &ureq::Agent, url: &str, limit: u64, what: &str) -> Result<String, String> {
    let mut resp = agent
        .get(url)
        .header("User-Agent", USER_AGENT)
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| map_http_err(e, what))?;
    resp.body_mut()
        .with_config()
        .limit(limit)
        .read_to_string()
        .map_err(|e| format!("{}: {}", what, e))
}

/// Запрос последнего релиза на GitHub. Токены не используются — репозиторий публичный.
pub fn check_for_update() -> Result<UpdateInfo, String> {
    let url = latest_release_url();
    let agent = api_agent();
    let resp = agent
        .get(&url)
        .header("User-Agent", USER_AGENT)
        .header("Accept", "application/vnd.github+json")
        .call();
    let mut resp = match resp {
        Ok(r) => r,
        Err(e) => return Err(map_http_err(e, "Не удалось проверить обновления")),
    };
    let text = resp
        .body_mut()
        .with_config()
        .limit(2 * 1024 * 1024)
        .read_to_string()
        .map_err(|e| format!("Не удалось прочитать ответ GitHub: {}", e))?;
    let rel: GhRelease = serde_json::from_str(&text).map_err(|e| format!("Некорректный ответ GitHub: {}", e))?;
    build_info_from_release(&current_version(), &rel)
}

/// Проверить обновление и запомнить результат для последующей установки.
pub fn check_and_store() -> Result<UpdateInfo, String> {
    let info = check_for_update()?;
    if let Ok(mut cell) = last_info_cell().lock() {
        *cell = Some(info.clone());
    }
    Ok(info)
}

pub fn parse_checksum(text: &str, asset_name: &str) -> Option<String> {
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let hash = parts.next().unwrap_or("");
        let name = parts.next().unwrap_or("").trim_start_matches('*');
        if name.eq_ignore_ascii_case(asset_name.trim()) && hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit()) {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

fn hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        s.push(HEX[(b >> 4) as usize] as char);
        s.push(HEX[(b & 0x0f) as usize] as char);
    }
    s
}

pub fn sha256_bytes(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    hex_lower(&h.finalize())
}

fn sha256_file(path: &Path) -> Result<String, String> {
    let mut f = File::open(path).map_err(|e| format!("Не открыть {}: {}", path.display(), e))?;
    let mut h = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf).map_err(|e| format!("Ошибка чтения {}: {}", path.display(), e))?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex_lower(&h.finalize()))
}

fn update_dir() -> PathBuf {
    std::env::temp_dir().join("HAYLAYTCS-update")
}

fn safe_asset_filename(name: &str) -> String {
    let base = Path::new(name)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("HAYLAYTCS-Setup.exe");
    if base.to_ascii_lowercase().ends_with("-setup.exe") {
        base.to_string()
    } else {
        "HAYLAYTCS-Setup.exe".to_string()
    }
}

/// Путь установленного приложения (инсталлятор ставит сюда по умолчанию).
pub fn installed_exe_path() -> PathBuf {
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        if !local.trim().is_empty() {
            return PathBuf::from(local).join("Programs").join("HAYLAYTCS").join("HAYLAYTCS.exe");
        }
    }
    std::env::current_exe().unwrap_or_else(|_| PathBuf::from("HAYLAYTCS.exe"))
}

fn ps_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

/// Скрипт PowerShell: подождать выхода приложения, тихо установить обновление и открыть новую версию.
pub fn installer_helper_script(setup: &Path, exe: &Path) -> String {
    let setup_q = ps_quote(&setup.to_string_lossy());
    let exe_q = ps_quote(&exe.to_string_lossy());
    let exe_arg = ps_quote(&format!("\"{}\"", exe.display()));
    format!(
        "Start-Sleep -Milliseconds 1600; Start-Process -FilePath {} -ArgumentList @('/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART','/SP-','/CLOSEAPPLICATIONS') -Wait -WindowStyle Hidden; if (Test-Path {}) {{ Start-Process -FilePath 'explorer.exe' -ArgumentList {} }}",
        setup_q, exe_q, exe_arg
    )
}

fn base64_bytes(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(T[((n >> 18) & 63) as usize] as char);
        out.push(T[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { T[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { T[(n & 63) as usize] as char } else { '=' });
    }
    out
}

/// UTF-16LE + base64 для `powershell.exe -EncodedCommand` (кириллица и пробелы в путях не ломаются).
pub fn encode_powershell_command(script: &str) -> String {
    let mut bytes = Vec::with_capacity(script.len() * 2);
    for unit in script.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    base64_bytes(&bytes)
}

fn powershell_exe() -> PathBuf {
    if let Ok(root) = std::env::var("SystemRoot") {
        let p = Path::new(&root).join("System32").join("WindowsPowerShell").join("v1.0").join("powershell.exe");
        if p.exists() {
            return p;
        }
    }
    PathBuf::from("powershell.exe")
}

fn spawn_installer_helper(setup: &Path, exe: &Path) -> Result<(), String> {
    let script = installer_helper_script(setup, exe);
    let encoded = encode_powershell_command(&script);
    let mut cmd = std::process::Command::new(powershell_exe());
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-WindowStyle",
        "Hidden",
        "-EncodedCommand",
        &encoded,
    ]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.spawn().map(|_| ()).map_err(|e| format!("Не удалось запустить установщик: {}", e))
}

fn download_installer(agent: &ureq::Agent, info: &UpdateInfo, dest: &Path) -> Result<(u64, u64), String> {
    let mut resp = agent
        .get(&info.asset_url)
        .header("User-Agent", USER_AGENT)
        .call()
        .map_err(|e| map_http_err(e, "Не удалось скачать обновление"))?;
    let total = if info.asset_size > 0 {
        info.asset_size
    } else {
        resp.body().content_length().unwrap_or(0)
    };
    if total > MAX_INSTALLER_BYTES {
        return Err("Файл обновления слишком большой".into());
    }
    let mut file = File::create(dest).map_err(|e| format!("Не создать {}: {}", dest.display(), e))?;
    let mut reader = resp.body_mut().as_reader();
    let mut buf = vec![0u8; 64 * 1024];
    let mut downloaded: u64 = 0;
    loop {
        let n = reader
            .read(&mut buf)
            .map_err(|e| format!("Ошибка загрузки обновления: {}", e))?;
        if n == 0 {
            break;
        }
        downloaded = downloaded.saturating_add(n as u64);
        if downloaded > MAX_INSTALLER_BYTES {
            return Err("Файл обновления слишком большой".into());
        }
        file.write_all(&buf[..n])
            .map_err(|e| format!("Не записать {}: {}", dest.display(), e))?;
        let progress = if total > 0 {
            (downloaded as f64 / total as f64).clamp(0.0, 1.0)
        } else {
            0.0
        };
        set_status(|s| {
            s.phase = "downloading".into();
            s.downloaded = downloaded;
            s.total = total;
            s.progress = progress;
            s.message = format!("Скачиваю {}…", info.asset_name);
        });
    }
    file.flush().map_err(|e| format!("Не записать {}: {}", dest.display(), e))?;
    Ok((downloaded, total))
}

fn install_worker(info: &UpdateInfo) -> Result<(), String> {
    let dir = update_dir();
    if dir.exists() {
        let _ = std::fs::remove_dir_all(&dir);
    }
    std::fs::create_dir_all(&dir).map_err(|e| format!("Не создать {}: {}", dir.display(), e))?;
    let setup_name = safe_asset_filename(&info.asset_name);
    let setup_path = dir.join(&setup_name);
    let agent = download_agent();

    // 1) скачиваем установщик с прогрессом
    reset_status(&info.latest, info.asset_size);
    let (downloaded, total) = match download_installer(&agent, info, &setup_path) {
        Ok(v) => v,
        Err(e) => {
            let _ = std::fs::remove_file(&setup_path);
            return Err(e);
        }
    };
    if downloaded == 0 {
        let _ = std::fs::remove_file(&setup_path);
        return Err("GitHub вернул пустой файл обновления".into());
    }
    if info.asset_size > 0 && downloaded != info.asset_size {
        let _ = std::fs::remove_file(&setup_path);
        return Err(format!(
            "Размер скачанного файла ({}) не совпадает с размером в релизе ({})",
            downloaded, info.asset_size
        ));
    }
    set_status(|s| {
        s.phase = "verifying".into();
        s.downloaded = downloaded;
        s.total = total;
        s.progress = 1.0;
        s.message = "Проверяю целостность файла (SHA-256)…".into();
    });

    // 2) сверяем SHA-256 с SHA256SUMS.txt из релиза
    let sums = fetch_text(&agent, &info.checksum_url, 1024 * 1024, "Не удалось скачать SHA256SUMS.txt")?;
    let expected = parse_checksum(&sums, &info.asset_name)
        .ok_or_else(|| format!("В SHA256SUMS.txt нет хеша для {}", info.asset_name))?;
    let actual = sha256_file(&setup_path)?;
    if actual != expected {
        let _ = std::fs::remove_file(&setup_path);
        return Err("Файл обновления повреждён (SHA-256 не совпал) — установка отменена".into());
    }

    // 3) запускаем тихий установщик; после установки он откроет новую версию
    let exe = installed_exe_path();
    spawn_installer_helper(&setup_path, &exe)?;
    set_status(|s| {
        s.phase = "installing".into();
        s.progress = 1.0;
        s.message = "Запускаю установщик… Приложение закроется и откроется заново.".into();
    });
    Ok(())
}

/// Запустить скачивание и установку последнего найденного обновления.
pub fn start_install(app: tauri::AppHandle) -> Result<(), String> {
    let info = last_info_cell()
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .ok_or_else(|| "Сначала проверь обновления".to_string())?;
    if !info.available {
        return Err("Установлена последняя версия".into());
    }
    if info.asset_url.trim().is_empty() {
        return Err("В релизе нет установщика HAYLAYTCS-Setup.exe".into());
    }
    if info.checksum_url.trim().is_empty() {
        return Err("В релизе нет SHA256SUMS.txt — обновление отменено из соображений безопасности".into());
    }
    if installing_flag().swap(true, Ordering::SeqCst) {
        return Err("Обновление уже скачивается".into());
    }
    reset_status(&info.latest, info.asset_size);
    let flag_cleanup_info = info.clone();
    std::thread::spawn(move || match install_worker(&flag_cleanup_info) {
        Ok(()) => {
            // даём фронтенду показать «Устанавливаю…» и выходим — установщик ждёт ~2 с
            std::thread::sleep(Duration::from_millis(900));
            app.exit(0);
        }
        Err(e) => {
            set_error(e);
            installing_flag().store(false, Ordering::SeqCst);
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_release(tag: &str) -> GhRelease {
        GhRelease {
            tag_name: tag.into(),
            name: format!("HAYLAYTCS {} — тест", tag),
            body: "### Что нового\n\n- Пункт **один**\n- `код`\n".into(),
            html_url: "https://github.com/Zubbyk/HAYLAYTCS/releases/tag/v9.9.9".into(),
            published_at: "2026-12-31T18:00:00Z".into(),
            assets: vec![
                GhAsset {
                    name: "HAYLAYTCS-9.9.9-portable.zip".into(),
                    size: 94480066,
                    browser_download_url: "https://github.com/Zubbyk/HAYLAYTCS/releases/download/v9.9.9/HAYLAYTCS-9.9.9-portable.zip".into(),
                },
                GhAsset {
                    name: "HAYLAYTCS-9.9.9-Setup.exe".into(),
                    size: 68821669,
                    browser_download_url: "https://github.com/Zubbyk/HAYLAYTCS/releases/download/v9.9.9/HAYLAYTCS-9.9.9-Setup.exe".into(),
                },
                GhAsset {
                    name: "SHA256SUMS.txt".into(),
                    size: 189,
                    browser_download_url: "https://github.com/Zubbyk/HAYLAYTCS/releases/download/v9.9.9/SHA256SUMS.txt".into(),
                },
            ],
        }
    }

    #[test]
    fn semver_comparison_and_dates() {
        assert_eq!(parse_version("v0.16.0").unwrap(), Version::new(0, 16, 0));
        assert!(parse_version("0.16.0") > parse_version("0.15.5"));
        assert!(parse_version("1.0.0") > parse_version("0.99.9"));
        assert!(parse_version("0.16.0") > parse_version("0.16.0-rc.1"));
        assert!(parse_version("v0.16.0").is_err() == false);
        assert!(parse_version("not-a-version").is_err());
        assert_eq!(format_date("2026-12-31T18:00:00Z"), "31.12.2026");
        assert_eq!(format_date("2026-01-05T00:00:00Z"), "05.01.2026");
        assert_eq!(format_date(""), "");
        assert_eq!(format_date("странная дата"), "странная дата");
    }

    #[test]
    fn release_parsing_picks_setup_and_checksum() {
        let rel = fake_release("v9.9.9");
        let info = build_info_from_release("0.16.0", &rel).unwrap();
        assert!(info.available);
        assert_eq!(info.current, "0.16.0");
        assert_eq!(info.latest, "9.9.9");
        assert_eq!(info.tag, "v9.9.9");
        assert_eq!(info.published_at, "31.12.2026");
        assert_eq!(info.asset_name, "HAYLAYTCS-9.9.9-Setup.exe");
        assert_eq!(info.asset_size, 68821669);
        assert!(info.asset_url.ends_with("/HAYLAYTCS-9.9.9-Setup.exe"));
        assert_eq!(info.checksum_name, "SHA256SUMS.txt");
        assert!(info.checksum_url.ends_with("/SHA256SUMS.txt"));
        assert!(info.notes.contains("Что нового"));

        // та же версия — обновление не предлагается
        let same = build_info_from_release("9.9.9", &rel).unwrap();
        assert!(!same.available);
        // более новая установленная версия
        let newer = build_info_from_release("10.0.0", &rel).unwrap();
        assert!(!newer.available);
    }

    #[test]
    fn release_without_setup_or_checksum_is_marked_unavailable_for_install() {
        let mut rel = fake_release("v9.9.9");
        rel.assets.retain(|a| a.name.ends_with(".zip"));
        let info = build_info_from_release("0.16.0", &rel).unwrap();
        assert!(info.available);
        assert!(info.asset_name.is_empty() && info.asset_url.is_empty());
        assert!(info.checksum_url.is_empty());
    }

    #[test]
    fn checksum_parsing_and_sha256_known_vectors() {
        assert_eq!(sha256_bytes(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(sha256_bytes(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        let sums = "AAAA  OTHER.exe\nBA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD  HAYLAYTCS-9.9.9-Setup.exe\n";
        assert_eq!(
            parse_checksum(sums, "haylaytcs-9.9.9-setup.exe").as_deref(),
            Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
        );
        assert_eq!(parse_checksum(sums, "missing.exe"), None);
        assert_eq!(parse_checksum("не хеш  file.exe", "file.exe"), None);
    }

    #[test]
    fn helper_script_is_silent_and_quotes_paths() {
        let script = installer_helper_script(
            Path::new(r"C:\Users\Test User\AppData\Local\Temp\HAYLAYTCS-update\HAYLAYTCS-9.9.9-Setup.exe"),
            Path::new(r"C:\Users\Test User\AppData\Local\Programs\HAYLAYTCS\HAYLAYTCS.exe"),
        );
        assert!(script.contains("Start-Sleep"));
        assert!(script.contains("/VERYSILENT"));
        assert!(script.contains("/SUPPRESSMSGBOXES"));
        assert!(script.contains("/NORESTART"));
        assert!(script.contains("/CLOSEAPPLICATIONS"));
        assert!(script.contains(r#"-FilePath 'C:\Users\Test User\AppData\Local\Temp\HAYLAYTCS-update\HAYLAYTCS-9.9.9-Setup.exe'"#));
        assert!(script.contains(r#"Start-Process -FilePath 'explorer.exe'"#));
        assert!(script.contains(r#"if (Test-Path 'C:\Users\Test User\AppData\Local\Programs\HAYLAYTCS\HAYLAYTCS.exe')"#));
        assert!(script.contains(r#"'"C:\Users\Test User\AppData\Local\Programs\HAYLAYTCS\HAYLAYTCS.exe"'"#));
        // одинарные кавычки в пути экранируются удвоением
        let q = installer_helper_script(Path::new(r"C:\O'Brien\Setup.exe"), Path::new(r"C:\O'Brien\app.exe"));
        assert!(q.contains(r#"'C:\O''Brien\Setup.exe'"#));
        assert!(!q.contains("cmd.exe"));
        assert!(!q.contains("start \"\""));
    }

    #[test]
    fn powershell_encoded_command_is_utf16le_base64() {
        assert_eq!(base64_bytes(b"hello"), "aGVsbG8=");
        assert_eq!(base64_bytes(b"ab"), "YWI=");
        assert_eq!(encode_powershell_command("echo 'Привет'"), "ZQBjAGgAbwAgACcAHwRABDgEMgQ1BEIEJwA=");
        let decoded = encode_powershell_command("Проверка 123");
        assert!(!decoded.contains(' ') && decoded.chars().all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '/' || c == '='));
    }

    #[test]
    fn safe_setup_filename_rejects_traversal_and_non_setup() {
        assert_eq!(safe_asset_filename("HAYLAYTCS-9.9.9-Setup.exe"), "HAYLAYTCS-9.9.9-Setup.exe");
        assert_eq!(safe_asset_filename(r"..\..\evil\HAYLAYTCS-Setup.exe"), "HAYLAYTCS-Setup.exe");
        assert_eq!(safe_asset_filename("evil.exe"), "HAYLAYTCS-Setup.exe");
    }
}
