use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use crate::model::*;
use crate::paths;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn hidden(cmd: &mut Command) -> &mut Command {
    // CREATE_NO_WINDOW + в щадящем режиме BELOW_NORMAL_PRIORITY_CLASS (0x4000)
    let mut flags = CREATE_NO_WINDOW;
    if paths::low_impact_active() {
        flags |= 0x0000_4000;
    }
    cmd.creation_flags(flags)
}

/// Порядок вариантов качества в интерфейсе: от компактного к максимальному.
pub const QUALITY_KEYS: [&str; 6] = ["hevc26", "hevc22", "hevc18", "hevc20_10", "h264", "h264_17"];

/// Привести ключ качества к известному пресету (неизвестные — к компактному hevc26).
pub fn normalize_quality(key: &str) -> &'static str {
    match key {
        "hevc22" => "hevc22",
        "hevc18" => "hevc18",
        "hevc20_10" => "hevc20_10",
        "h264" => "h264",
        "h264_17" => "h264_17",
        _ => "hevc26",
    }
}

pub fn quality_label(key: &str) -> &'static str {
    match key {
        "hevc22" => "Высокое · HEVC CRF 22 (1080p60)",
        "hevc18" => "Очень высокое HQ · HEVC CRF 18 (1080p60)",
        "hevc20_10" => "Лучшее качество 10-bit HQ · HEVC CRF 20 (1080p60)",
        "h264" => "Совместимость · H.264 CRF 23 (1080p60)",
        "h264_17" => "Совместимость HQ · H.264 CRF 17 (1080p60)",
        _ => "Самое компактное · HEVC CRF 26 (1080p60)",
    }
}

pub fn quality_video_args(key: &str) -> Vec<&'static str> {
    match normalize_quality(key) {
        "hevc22" => vec!["-c:v", "libx265", "-preset", "fast", "-crf", "22", "-tag:v", "hvc1", "-x265-params", "log-level=error"],
        // HQ: медленнее кодируется, но заметно чище картинка и меньше артефактов в движении
        "hevc18" => vec!["-c:v", "libx265", "-preset", "medium", "-crf", "18", "-tag:v", "hvc1", "-x265-params", "log-level=error"],
        // HQ 10-bit: плавные градиенты и меньше бандинга в дыму/тёмных сценах
        "hevc20_10" => vec![
            "-c:v", "libx265", "-preset", "medium", "-crf", "20", "-pix_fmt", "yuv420p10le", "-profile:v", "main10", "-tag:v", "hvc1",
            "-x265-params", "log-level=error",
        ],
        "h264" => vec!["-c:v", "libx264", "-preset", "slow", "-crf", "23"],
        // HQ H.264: высокий битрейт для совместимости с любыми плеерами
        "h264_17" => vec!["-c:v", "libx264", "-preset", "slow", "-crf", "17"],
        _ => vec!["-c:v", "libx265", "-preset", "fast", "-crf", "26", "-tag:v", "hvc1", "-x265-params", "log-level=error"],
    }
}

/// Аудио: для HQ-пресетов 192k вместо 128k.
fn audio_args(key: &str) -> [&'static str; 4] {
    let bitrate = match normalize_quality(key) {
        "hevc18" | "hevc20_10" | "h264_17" => "192k",
        _ => "128k",
    };
    ["-c:a", "aac", "-b:a", bitrate]
}

#[derive(Clone, Debug, Default)]
pub struct GpuInfo {
    pub hevc: Option<&'static str>,
    pub h264: Option<&'static str>,
}

/// Короткий тест: запускается ли аппаратный энкодер ffmpeg на этом ПК.
fn encoder_works(enc: &str) -> bool {
    let ffmpeg = paths::ffmpeg_exe();
    if !ffmpeg.exists() {
        return false;
    }
    let out = Command::new(&ffmpeg)
        .args(["-hide_banner", "-v", "error", "-f", "lavfi", "-i", "color=c=black:s=256x144:r=25:d=0.2", "-c:v", enc, "-f", "null", "-"])
        .creation_flags(CREATE_NO_WINDOW)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    matches!(out, Ok(s) if s.success())
}

/// Найти доступный аппаратный HEVC/H.264 кодировщик (NVIDIA NVENC, AMD AMF, Intel QSV).
pub fn gpu_info() -> &'static GpuInfo {
    static INFO: OnceLock<GpuInfo> = OnceLock::new();
    INFO.get_or_init(|| {
        let mut info = GpuInfo::default();
        for enc in ["hevc_nvenc", "hevc_amf", "hevc_qsv"] {
            if encoder_works(enc) {
                info.hevc = Some(enc);
                break;
            }
        }
        for enc in ["h264_nvenc", "h264_amf", "h264_qsv"] {
            if encoder_works(enc) {
                info.h264 = Some(enc);
                break;
            }
        }
        info
    })
}

pub fn gpu_label() -> String {
    let info = gpu_info();
    let enc = info.hevc.or(info.h264);
    match enc {
        Some("hevc_nvenc") | Some("h264_nvenc") => "NVIDIA NVENC".into(),
        Some("hevc_amf") | Some("h264_amf") => "AMD AMF".into(),
        Some("hevc_qsv") | Some("h264_qsv") => "Intel Quick Sync".into(),
        _ => "не найден".into(),
    }
}

pub fn gpu_available() -> bool {
    let info = gpu_info();
    info.hevc.is_some() || info.h264.is_some()
}

/// GPU-аргументы кодирования для выбранного качества; None — если GPU недоступен.
fn gpu_video_args(key: &str) -> Option<Vec<String>> {
    let k = normalize_quality(key);
    let info = gpu_info();
    let hevc = k.starts_with("hevc");
    let enc = if hevc { info.hevc? } else { info.h264? };
    let mut a: Vec<String> = vec!["-c:v".into(), enc.into()];
    if enc.ends_with("_nvenc") {
        let (preset, cq) = match k {
            "hevc26" => ("p4", "31"),
            "hevc22" => ("p5", "27"),
            "hevc18" => ("p6", "23"),
            "hevc20_10" => ("p6", "24"),
            "h264" => ("p5", "27"),
            "h264_17" => ("p6", "22"),
            _ => ("p4", "29"),
        };
        a.extend(["-preset", preset, "-tune", "hq", "-rc", "vbr", "-cq", cq, "-b:v", "0"].iter().map(|s| s.to_string()));
    } else if enc.ends_with("_qsv") {
        let gq = match k {
            "hevc26" => "28",
            "hevc22" => "24",
            "hevc18" => "20",
            "hevc20_10" => "21",
            "h264" => "24",
            "h264_17" => "19",
            _ => "26",
        };
        a.extend(["-preset", "medium", "-global_quality", gq].iter().map(|s| s.to_string()));
    } else if enc.ends_with("_amf") {
        let br = match k {
            "hevc26" => "8M",
            "hevc22" => "12M",
            "hevc18" => "20M",
            "hevc20_10" => "16M",
            "h264" => "10M",
            "h264_17" => "18M",
            _ => "10M",
        };
        a.extend(["-quality", "quality", "-rc", "vbr", "-b:v", br].iter().map(|s| s.to_string()));
    }
    if hevc {
        a.extend(["-tag:v", "hvc1"].map(String::from));
    }
    if k == "hevc20_10" {
        a.extend(["-profile:v", "main10", "-pix_fmt", "yuv420p10le"].map(String::from));
    }
    Some(a)
}

fn cpu_video_args(key: &str) -> Vec<String> {
    quality_video_args(key).into_iter().map(String::from).collect()
}

/// Варианты кодирования: [GPU (если включён и доступен), CPU x265/x264].
/// При ошибке GPU-попытки кодирование автоматически повторяется на CPU.
fn video_attempts(key: &str) -> Vec<Vec<String>> {
    let cpu = cpu_video_args(key);
    if paths::accel_settings().gpu_encode {
        if let Some(gpu) = gpu_video_args(key) {
            return vec![gpu, cpu];
        }
    }
    vec![cpu]
}

fn tasklist_pids(image: &str) -> HashSet<u32> {
    let mut pids = HashSet::new();
    let mut cmd = Command::new("tasklist");
    cmd.args(["/FI", &format!("IMAGENAME eq {}", image), "/FO", "CSV", "/NH"]);
    hidden(&mut cmd);
    let out = match cmd.output() {
        Ok(o) => o,
        Err(_) => return pids,
    };
    let text = String::from_utf8_lossy(&out.stdout);
    for line in text.lines() {
        let line = line.trim();
        if !line.starts_with('"') {
            continue;
        }
        let mut parts = line.split("\",\"");
        let name = parts.next().unwrap_or("").trim_start_matches('"').to_lowercase();
        let pid = parts.next().unwrap_or("").trim_end_matches('"');
        if name == image.to_lowercase() {
            if let Ok(p) = pid.parse::<u32>() {
                pids.insert(p);
            }
        }
    }
    pids
}

fn ffprobe_duration(ffprobe: &Path, file: &Path) -> Option<f64> {
    let mut cmd = Command::new(ffprobe);
    cmd.args(["-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0"]).arg(file);
    hidden(&mut cmd);
    let out = cmd.output().ok()?;
    String::from_utf8_lossy(&out.stdout).trim().parse::<f64>().ok()
}

// ------------------------- session splitting -------------------------

pub fn split_sessions(clips: &[Highlight]) -> Vec<Vec<Highlight>> {
    let mut sorted: Vec<Highlight> = clips.to_vec();
    sorted.sort_by_key(|h| h.start_tick);
    let mut sessions: Vec<Vec<Highlight>> = vec![];
    for h in sorted {
        let first_start = h.segments.first().map(|s| s[0]).unwrap_or(h.start_tick);
        let mut placed = false;
        for s in sessions.iter_mut() {
            let last_end = s.last().unwrap().segments.last().map(|x| x[1]).unwrap_or(0);
            if first_start > last_end + 8 {
                s.push(h.clone());
                placed = true;
                break;
            }
        }
        if !placed {
            sessions.push(vec![h]);
        }
    }
    sessions.sort_by_key(|s| s[0].start_tick);
    sessions
}

#[derive(Clone, Debug)]
struct Task {
    hid: String,
    player: String,
    kind: String,
    round: i64,
    seg_idx: usize,
    seg_count: usize,
    start: i64,
    end: i64,
}

fn flatten_tasks(session: &[Highlight]) -> Vec<Task> {
    let mut tasks = vec![];
    for h in session {
        for (si, seg) in h.segments.iter().enumerate() {
            tasks.push(Task {
                hid: h.id.clone(),
                player: h.player.clone(),
                kind: h.kind.clone(),
                round: h.round,
                seg_idx: si,
                seg_count: h.segments.len(),
                start: seg[0].max(3),
                end: seg[1].max(seg[0].max(3) + 64),
            });
        }
    }
    tasks.sort_by_key(|t| t.start);
    tasks
}

fn build_cfg(tasks: &[Task], rec_dir: &Path, fps: i64, crf: i64, hide_killfeed: bool) -> String {
    let mut lines: Vec<String> = vec![
        "mirv_streams record screen enabled 1".into(),
        format!("mirv_streams record fps {}", fps),
        format!(r#"mirv_streams record name "{}""#, rec_dir.display()),
        format!(r#"mirv_streams settings add ffmpeg hltc "-c:v libx264 -preset veryfast -crf {crf} -pix_fmt yuv420p -movflags +faststart {{QUOTE}}{{AFX_OUTPUT_FILE}}{{QUOTE}}""#),
        r#"mirv_streams settings edit hltc path "{RECORD_PATH}\{TAKE}{TAKE_NUMBER}.mp4""#.into(),
        "mirv_streams settings edit afxDefault settings hltc".into(),
        "mirv_streams record startMovieWav 1".into(),
        "mirv_cmd clear".into(),
        "cl_hud_telemetry_frametime_show 0".into(),
        "cl_hud_telemetry_ping_show 0".into(),
        "cl_hud_telemetry_net_misdelivery_show 0".into(),
        "cl_hud_telemetry_net_quality_graph_show 0".into(),
        "cl_hud_telemetry_serverrecvmargin_graph_show 0".into(),
        "cl_hud_telemetry_net_detailed 0".into(),
        "cl_showfps 0".into(),
    ];
    let first = &tasks[0];
    let jump_to = (first.start - 20).max(0);
    // demo_ui_mode 0 убирает панель управления демо; дополнительно прячем её через Panorama,
    // чтобы нижняя полоса управления не могла случайно попасть в кадр
    let mut init = "demo_ui_mode 0; mirv_panorama panelstyle panelId=trueview_row opacity=0; mirv_panorama panelstyle panelId=HudDemoController opacity=0; mirv_panorama panelstyle parentId=HudDemoController panelId=Contents opacity=0; demo_timescale 1".to_string();
    if hide_killfeed {
        // кастомный киллфид рисуется приложением в финальном ffmpeg-проходе — штатный HUD-киллфид CS2 прячем
        init.push_str("; mirv_panorama panelstyle panelId=HudDeathNotice opacity=0");
    }
    if jump_to > 10 {
        init.push_str(&format!("; demo_gototick {}", jump_to));
    }
    lines.push(format!(r#"mirv_cmd addAtTick 2 "{}""#, init));
    for (i, t) in tasks.iter().enumerate() {
        if i == 0 {
            lines.push(format!(r#"mirv_cmd addAtTick {} "demo_ui_mode 0; demo_timescale 1; mirv_streams record start""#, t.start));
        } else {
            lines.push(format!(r#"mirv_cmd addAtTick {} "demo_ui_mode 0; mirv_streams record start""#, t.start));
        }
        if i + 1 < tasks.len() {
            let nxt = &tasks[i + 1];
            let jump = (t.end + 1).max(nxt.start - 20);
            lines.push(format!(r#"mirv_cmd addAtTick {} "mirv_streams record end; demo_gototick {}""#, t.end, jump));
        } else {
            lines.push(format!(r#"mirv_cmd addAtTick {} "mirv_streams record end""#, t.end));
            lines.push(format!(r#"mirv_cmd addAtTick {} "quit""#, t.end + 25));
        }
    }
    lines.join("\n") + "\n"
}

// ------------------------- recording -------------------------

struct SessionResult {
    takes: HashMap<usize, (PathBuf, PathBuf)>,
}

#[allow(clippy::too_many_arguments)]
fn record_session(
    demo_path: &Path,
    session: &[Highlight],
    steamid: &str,
    rec_dir: &Path,
    width: i64,
    height: i64,
    fps: i64,
    crf: i64,
    skip_cs2_check: bool,
    wait_all_cs2: bool,
    hide_killfeed: bool,
    mut on_take_start: impl FnMut(usize, Option<&Task>),
    mut on_take_finish: impl FnMut(usize, Option<&Task>),
) -> Result<SessionResult, String> {
    let hlae = paths::hlae_exe();
    let hook = paths::hlae_hook();
    let ffmpeg = paths::ffmpeg_exe();
    for f in [&hlae, &hook, &ffmpeg] {
        if !f.exists() {
            return Err(format!("Не найден {}. Скачай HLAE 2.194.0 в tools/hlae и ffmpeg в tools/hlae/ffmpeg/bin", f.display()));
        }
    }
    let cs2 = paths::find_cs2_exe()?;
    if !skip_cs2_check && !tasklist_pids("cs2.exe").is_empty() {
        return Err("CS2 уже запущен. Закрой игру (и FACEIT Anti-Cheat) перед нарезкой.".into());
    }
    if !tasklist_pids("FACEITClient.exe").is_empty() || !tasklist_pids("FACEITService.exe").is_empty() {
        return Err("FACEIT Anti-Cheat ещё работает. Закрой его перед нарезкой.".into());
    }
    if tasklist_pids("steam.exe").is_empty() {
        return Err("Steam не запущен. Открой Steam и повтори нарезку — CS2 без него не стартует.".into());
    }
    let tasks = flatten_tasks(session);
    std::fs::create_dir_all(rec_dir).map_err(|e| format!("Не создать {}: {}", rec_dir.display(), e))?;
    let game_csgo = cs2.parent().unwrap().parent().unwrap().parent().unwrap().join("csgo");
    let cfg_name = format!("hltc_{}.cfg", &uuid_like());
    let cfg_path = game_csgo.join("cfg").join(&cfg_name);
    let console_log = game_csgo.join("console.log");
    std::fs::write(&cfg_path, build_cfg(&tasks, rec_dir, fps, crf, hide_killfeed)).map_err(|e| format!("Не записать cfg: {}", e))?;
    let _ = std::fs::remove_file(&console_log);

    let cmdline = format!(
        r#"-insecure -novid -condebug +mirv_pov x{} +playdemo "{}" +exec {} -w {} -h {} -sw"#,
        steamid,
        demo_path.display(),
        cfg_name,
        width,
        height
    );
    let mut cmd = Command::new(&hlae);
    cmd.args([
        "-noGui", "-autoStart", "-noConfig", "-afxDisableSteamStorage", "-customLoader",
        "-hookDllPath", &hook.to_string_lossy(), "-programPath", &cs2.to_string_lossy(), "-cmdLine", &cmdline,
    ]);
    let _ = cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    let mut child = cmd.spawn().map_err(|e| format!("Не запустить HLAE: {}", e))?;
    let t0 = Instant::now();
    let mut rc: Option<i32> = None;
    loop {
        match child.try_wait() {
            Ok(Some(st)) => {
                rc = Some(st.code().unwrap_or(-1));
                break;
            }
            Ok(None) => {
                if t0.elapsed() > Duration::from_secs(40) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(_) => break,
        }
    }
    if let Some(code) = rc {
        if code != 0 {
            let _ = std::fs::remove_file(&cfg_path);
            return Err(format!("HLAE не смог запустить CS2 (код {}; 2002 = доступ запрещён). Закрой CS2 и FACEIT Anti-Cheat.", code));
        }
    }
    let expected: f64 = tasks.iter().map(|t| (t.end - t.start) as f64 / 64.0).sum();
    let base_timeout = if wait_all_cs2 { 45.0 } else { 100.0 };
    let timeout = Duration::from_secs_f64(base_timeout + expected + tasks.len() as f64 * 6.0);
    let start = Instant::now();
    let mut our_pids: HashSet<u32> = HashSet::new();
    let mut started = false;
    let mut log_offset: u64 = 0;
    let mut cur_take: Option<usize> = None;
    let mut reader: Option<File> = None;
    while start.elapsed() < timeout {
        if wait_all_cs2 {
            // параллельный запуск: ждём, пока появятся процессы CS2 и затем все завершатся
            let now = tasklist_pids("cs2.exe");
            if !now.is_empty() {
                started = true;
            }
            if started && now.is_empty() {
                break;
            }
            if !started && start.elapsed() > Duration::from_secs(75) {
                break;
            }
        } else {
            let now_pids = tasklist_pids("cs2.exe");
            let new_pids: Vec<u32> = now_pids.difference(&our_pids).copied().collect();
            for p in new_pids {
                our_pids.insert(p);
                started = true;
            }
            if started && now_pids.is_disjoint(&our_pids) {
                break;
            }
        }
        // хвост console.log (только в последовательном режиме — в параллельном процессы делят один лог)
        if !wait_all_cs2 {
            if reader.is_none() && console_log.exists() {
                reader = File::open(&console_log).ok();
            }
            if let Some(f) = reader.as_mut() {
                let len = f.metadata().map(|m| m.len()).unwrap_or(0);
                if len < log_offset {
                    log_offset = 0;
                }
                if len > log_offset {
                    let _ = f.seek(SeekFrom::Start(log_offset));
                    let mut buf = Vec::new();
                    let _ = f.read_to_end(&mut buf);
                    log_offset = len;
                    let text = String::from_utf8_lossy(&buf);
                    for line in text.lines() {
                        if let Some(pos) = line.find("Recording to \"") {
                            let rest = &line[pos + 13..];
                            if let Some(tpos) = rest.rfind("take") {
                                let digits: String = rest[tpos + 4..].chars().take_while(|c| c.is_ascii_digit()).collect();
                                if let Ok(idx) = digits.parse::<usize>() {
                                    cur_take = Some(idx);
                                    let task = tasks.get(idx);
                                    on_take_start(idx, task);
                                }
                            }
                        } else if line.contains("Finishing recording") {
                            if let Some(idx) = cur_take {
                                let task = tasks.get(idx);
                                on_take_finish(idx, task);
                            }
                        }
                    }
                }
            }
        }
        std::thread::sleep(Duration::from_millis(350));
    }
    if start.elapsed() >= timeout {
        let to_kill = if wait_all_cs2 { tasklist_pids("cs2.exe") } else { our_pids.clone() };
        for pid in &to_kill {
            let mut c = Command::new("taskkill");
            c.args(["/PID", &pid.to_string(), "/F"]);
            hidden(&mut c);
            let _ = c.output();
        }
        std::thread::sleep(Duration::from_millis(1200));
    }
    let _ = std::fs::remove_file(&cfg_path);

    let mut takes = HashMap::new();
    for i in 0..tasks.len() {
        let v = rec_dir.join(format!("take{:04}.mp4", i));
        let a = rec_dir.join(format!("take{:04}", i)).join("audio.wav");
        if v.exists() && v.metadata().map(|m| m.len()).unwrap_or(0) > 10_000 {
            takes.insert(i, (v, a));
        }
    }
    Ok(SessionResult { takes })
}

fn uuid_like() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let pid = std::process::id();
    format!("{:x}{:x}", (nanos as u64) ^ (pid as u64 * 0x9E37_79B9), (nanos >> 64) as u64)
}

/// Быстрый промежуточный кодек для временных POV-клипов жертв (их всё равно перекодирует
/// compose/duel в финальном качестве): почти без потерь (CRF 10), но в разы быстрее x265.
fn fast_intermediate_video_args() -> Vec<&'static str> {
    vec!["-c:v", "libx264", "-preset", "veryfast", "-crf", "10", "-pix_fmt", "yuv420p"]
}

fn encode_clip(
    ffmpeg: &Path,
    ffprobe: &Path,
    takes: &[(PathBuf, PathBuf)],
    out_file: &Path,
    quality: &str,
    h: &Highlight,
    effects: bool,
    fast_intermediate: bool,
    kf: &crate::killfeed::KillfeedCtx,
) -> (bool, Option<f64>, String) {
    let out_abs = std::path::absolute(out_file).unwrap_or_else(|_| out_file.to_path_buf());
    if let Some(parent) = out_abs.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let n = takes.len();
    let has_audio = takes.iter().all(|(_, a)| a.exists());
    // эффекты (только по переключателю): вспышки на килах + озвучка хедшотов/мультикилов
    let flashes = if effects { crate::fx::kill_fx(h) } else { Vec::new() };
    let raw_cues = if effects && has_audio { crate::fx::sfx_cues(h) } else { Vec::new() };
    let fx_dir = if !raw_cues.is_empty() { crate::fx::ensure_assets().ok() } else { None };
    let cues = if fx_dir.is_some() { raw_cues } else { Vec::new() };
    let first_sfx_input = n * if has_audio { 2 } else { 1 };
    let kf_first_input = first_sfx_input + cues.len();
    // кастомный киллфид: только финальные клипы (не быстрые промежуточные POV жертв)
    let kf_rows = if !fast_intermediate && kf.enabled { crate::killfeed::rows_for(h, kf) } else { Vec::new() };
    let kf_assets = if kf_rows.is_empty() {
        None
    } else {
        let base_dir = out_abs.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| out_abs.clone());
        crate::killfeed::KillfeedAssets::prepare(&kf_rows, &base_dir)
    };
    let kf_inputs: Vec<PathBuf> = kf_assets.as_ref().map(|a| a.inputs.clone()).unwrap_or_default();
    let need_filter = n > 1 || !flashes.is_empty() || !cues.is_empty() || kf_assets.is_some();
    let mut fc_parts: Vec<String> = Vec::new();
    let mut v_cur = String::new();
    let mut a_cur = String::new();
    if need_filter {
        if n == 1 {
            fc_parts.push("[0:v]null[vbase0]".into());
            v_cur = "[vbase0]".into();
            if has_audio {
                fc_parts.push("[1:a]anull[abase0]".into());
                a_cur = "[abase0]".into();
            }
        } else if has_audio {
            let mut fc = String::new();
            for i in 0..n {
                fc.push_str(&format!("[{}:v:0][{}:a:0]", 2 * i, 2 * i + 1));
            }
            fc.push_str(&format!("concat=n={}:v=1:a=1[vbase0][abase0]", n));
            fc_parts.push(fc);
            v_cur = "[vbase0]".into();
            a_cur = "[abase0]".into();
        } else {
            let mut fc = String::new();
            for i in 0..n {
                fc.push_str(&format!("[{}:v:0]", i));
            }
            fc.push_str(&format!("concat=n={}:v=1:a=0[vbase0]", n));
            fc_parts.push(fc);
            v_cur = "[vbase0]".into();
        }
    }
    if !flashes.is_empty() {
        // полупрозрачная вспышка: 3 короткие фазы затухания; золотая на хедшотах/мультикилах, белая на обычных килах
        let mut chain: Vec<String> = Vec::new();
        for k in &flashes {
            let strong = k.headshot || k.index >= 2;
            let color = if strong { "0xffdf8a" } else { "white" };
            let phases: [(f64, f64, f64); 3] = if strong {
                [(-0.02, 0.08, 0.42), (0.06, 0.09, 0.24), (0.15, 0.12, 0.10)]
            } else {
                [(-0.02, 0.07, 0.30), (0.05, 0.08, 0.16), (0.13, 0.10, 0.07)]
            };
            for (off, dur, alpha) in phases {
                let t0 = (k.time + off).max(0.0);
                let t1 = (k.time + off + dur).max(t0 + 0.02);
                chain.push(format!(
                    "drawbox=x=0:y=0:w=iw:h=ih:color={}@{:.2}:t=fill:enable='between(t,{:.3},{:.3})'",
                    color, alpha, t0, t1
                ));
            }
        }
        fc_parts.push(format!("{}{}[vfx]", v_cur, chain.join(",")));
        v_cur = "[vfx]".into();
    }
    if let Some(assets) = &kf_assets {
        let (chain, last) = assets.filter_chain(&v_cur, kf_first_input, "kf");
        fc_parts.extend(chain);
        v_cur = last;
    }
    if has_audio && !cues.is_empty() {
        let mut mix = String::new();
        mix.push_str(&a_cur);
        for (ci, cue) in cues.iter().enumerate() {
            let idx = first_sfx_input + ci;
            let delay_ms = (cue.time.max(0.0) * 1000.0).round() as u64;
            fc_parts.push(format!("[{}:a]adelay={}:all=1,volume=5dB[asfx{}]", idx, delay_ms, ci));
            mix.push_str(&format!("[asfx{}]", ci));
        }
        fc_parts.push(format!(
            "{}amix=inputs={}:duration=first:dropout_transition=0:normalize=0[amixed]",
            mix,
            1 + cues.len()
        ));
        fc_parts.push("[amixed]alimiter=limit=0.95:level=false[afinal]".into());
        a_cur = "[afinal]".into();
    }
    let attempt = |vargs: &[String]| -> Result<std::process::Output, String> {
        let abs = |p: &Path| -> PathBuf {
            if p.is_absolute() {
                p.to_path_buf()
            } else {
                std::env::current_dir().map(|c| c.join(p)).unwrap_or_else(|_| p.to_path_buf())
            }
        };
        let mut cmd = Command::new(ffmpeg);
        cmd.args(["-y", "-v", "error"]);
        for (v, a) in takes {
            cmd.arg("-i").arg(abs(v));
            if has_audio {
                cmd.arg("-i").arg(abs(a));
            }
        }
        if let Some(dir) = &fx_dir {
            for cue in &cues {
                cmd.arg("-i").arg(abs(&dir.join(cue.kind.filename())));
            }
        }
        for p in &kf_inputs {
            cmd.arg("-i").arg(abs(p));
        }
        if need_filter {
            if std::env::var("HLTC_FX_DEBUG").is_ok() {
                eprintln!("FX_GRAPH: {}", fc_parts.join(";"));
            }
            cmd.args(["-filter_complex", &fc_parts.join(";"), "-map", &v_cur]);
            if has_audio {
                cmd.args(["-map", &a_cur]);
            }
        } else {
            cmd.args(["-map", "0:v:0"]);
            if has_audio {
                cmd.args(["-map", "1:a:0"]);
            }
        }
        for a in vargs {
            cmd.arg(a);
        }
        if has_audio {
            for a in audio_args(quality) {
                cmd.arg(a);
            }
        }
        cmd.args(["-movflags", "+faststart"]).arg(&out_abs);
        if let Some(assets) = &kf_assets {
            cmd.current_dir(&assets.dir);
        }
        hidden(&mut cmd);
        cmd.output().map_err(|e| format!("ffmpeg: {}", e))
    };
    let attempts: Vec<Vec<String>> = if fast_intermediate {
        vec![fast_intermediate_video_args().iter().map(|s| s.to_string()).collect()]
    } else {
        video_attempts(quality)
    };
    let mut last_err = String::new();
    let mut outcome: Option<(bool, Option<f64>, String)> = None;
    for (idx, vargs) in attempts.iter().enumerate() {
        match attempt(vargs) {
            Ok(out) if out.status.success() && out_abs.exists() && out_abs.metadata().map(|m| m.len()).unwrap_or(0) >= 1000 => {
                let dur = ffprobe_duration(ffprobe, &out_abs);
                if out_abs != out_file {
                    // на всякий случай: если out_file был относительным, результат уже по нужному пути
                }
                outcome = Some((true, dur, String::new()));
                break;
            }
            Ok(out) => {
                let err = String::from_utf8_lossy(&out.stderr);
                last_err = err.chars().take(400).collect();
            }
            Err(e) => last_err = e,
        }
        if idx + 1 < attempts.len() {
            // GPU-попытка не удалась — чистим частичный файл и пробуем CPU-фолбэк
            let _ = std::fs::remove_file(&out_abs);
        }
    }
    if let Some(assets) = &kf_assets {
        let _ = std::fs::remove_dir_all(&assets.dir);
    }
    outcome.unwrap_or((false, None, last_err))
}

pub fn read_manifest(out_dir: &Path) -> std::collections::BTreeMap<String, ClipResult> {
    let path = out_dir.join("manifest.json");
    let Ok(text) = std::fs::read_to_string(&path) else { return Default::default() };
    let raw: std::collections::BTreeMap<String, ClipResult> = serde_json::from_str(&text).unwrap_or_default();
    raw.into_iter()
        .filter(|(_, r)| r.file.as_ref().map(|f| out_dir.join(f).exists()).unwrap_or(false))
        .collect()
}

/// Результат записи одной сессии (тейки + метаданные) до кодирования.
pub struct PendingSession {
    rec_dir: PathBuf,
    session: Vec<Highlight>,
    tasks: Vec<Task>,
    takes: HashMap<usize, (PathBuf, PathBuf)>,
}

/// Только записать тейки (без кодирования). Сессии можно запускать параллельно (parallel=true: до 2 CS2).
/// progress(frac 0..1, stage, message) — прогресс этапа записи.
pub fn record_takes_only(
    analysis: &Analysis,
    highlights: &[Highlight],
    out_dir: &Path,
    progress: &(dyn Fn(f64, &str, &str) + Sync),
    parallel: bool,
    hide_killfeed: bool,
) -> Result<Vec<PendingSession>, String> {
    if highlights.is_empty() {
        return Ok(vec![]);
    }
    std::fs::create_dir_all(out_dir).map_err(|e| format!("Не создать папку матча: {}", e))?;
    let mut ordered: Vec<Highlight> = highlights.to_vec();
    ordered.sort_by(|a, b| b.score.cmp(&a.score).then(a.start_tick.cmp(&b.start_tick)));
    let rec_sec: HashMap<String, f64> = ordered
        .iter()
        .map(|h| (h.id.clone(), h.segments.iter().map(|s| (s[1] - s[0]) as f64).sum::<f64>() / 64.0))
        .collect();
    let total_rec: f64 = ordered.iter().map(|h| rec_sec.get(&h.id).copied().unwrap_or(0.0)).sum::<f64>().max(0.001);
    let done_rec = std::sync::Mutex::new(0.0f64);
    let report_rec = |msg: &str, stage: &str| {
        let d = *done_rec.lock().unwrap();
        progress((d / total_rec).clamp(0.0, 0.995), stage, msg);
    };

    // группировка по игрокам в порядке первого появления
    let mut players_order: Vec<String> = vec![];
    let mut by_player: HashMap<String, Vec<Highlight>> = HashMap::new();
    for h in &ordered {
        if !by_player.contains_key(&h.steamid) {
            players_order.push(h.steamid.clone());
        }
        by_player.entry(h.steamid.clone()).or_default().push(h.clone());
    }
    let mut jobs: Vec<(String, Vec<Highlight>)> = vec![];
    for sid in &players_order {
        let pl_clips = by_player.get(sid).cloned().unwrap_or_default();
        for session in split_sessions(&pl_clips) {
            jobs.push((sid.clone(), session));
        }
    }
    let do_parallel = parallel && jobs.len() > 1;
    if do_parallel {
        if !tasklist_pids("cs2.exe").is_empty() {
            return Err("CS2 уже запущен. Закрой игру (и FACEIT Anti-Cheat) перед нарезкой.".into());
        }
        if !tasklist_pids("FACEITClient.exe").is_empty() || !tasklist_pids("FACEITService.exe").is_empty() {
            return Err("FACEIT Anti-Cheat ещё работает. Закрой его перед нарезкой.".into());
        }
        if tasklist_pids("steam.exe").is_empty() {
            return Err("Steam не запущен. Открой Steam и повтори нарезку — CS2 без него не стартует.".into());
        }
    }

    let run_one = |sid: &str, session: &[Highlight], skip_cs2: bool, wait_all: bool| -> Result<PendingSession, String> {
        let rec_dir = out_dir.join(format!("_takes_{}", uuid_like()));
        let _ = std::fs::remove_dir_all(&rec_dir);
        std::fs::create_dir_all(&rec_dir).ok();
        let tasks = flatten_tasks(session);
        let seg_done = std::cell::RefCell::new(HashMap::<String, i64>::new());
        let seg_total: HashMap<String, i64> = session.iter().map(|h| (h.id.clone(), h.segments.len() as i64)).collect();
        let takes_res = record_session(
            Path::new(&analysis.meta.demo),
            session,
            sid,
            &rec_dir,
            1920,
            1080,
            60,
            18,
            skip_cs2,
            wait_all,
            hide_killfeed,
            |_idx, task| {
                if let Some(t) = task {
                    let part = if t.seg_count > 1 { format!(" (часть {}/{})", t.seg_idx + 1, t.seg_count) } else { String::new() };
                    report_rec(&format!("Пишу POV {} · {} · раунд {}{}", t.player, t.kind, t.round, part), "record");
                }
            },
            |_idx, task| {
                if let Some(t) = task {
                    let mut sd = seg_done.borrow_mut();
                    let c = sd.entry(t.hid.clone()).or_insert(0);
                    *c += 1;
                    let total = *seg_total.get(&t.hid).unwrap_or(&1) as f64;
                    let w = rec_sec.get(&t.hid).copied().unwrap_or(0.0) / total.max(1.0);
                    *done_rec.lock().unwrap() += w;
                    let msg = format!("Записан сегмент: {} · {} · раунд {}", t.player, t.kind, t.round);
                    drop(sd);
                    report_rec(&msg, "record");
                }
            },
        );
        match takes_res {
            Ok(r) => Ok(PendingSession { rec_dir, session: session.to_vec(), tasks, takes: r.takes }),
            Err(e) => {
                let _ = std::fs::remove_dir_all(&rec_dir);
                Err(e)
            }
        }
    };

    let mut pending: Vec<PendingSession> = vec![];
    let mut parallel_ok = do_parallel;
    if do_parallel {
        'outer: for chunk in jobs.chunks(2) {
            let chunk_res: Vec<Result<PendingSession, String>> = std::thread::scope(|scope| {
                let mut handles = vec![];
                for (sid, session) in chunk {
                    let runner = &run_one;
                    handles.push(scope.spawn(move || runner(sid, session, true, true)));
                }
                handles.into_iter().map(|h| h.join().unwrap_or_else(|_| Err("Поток записи POV упал".into()))).collect()
            });
            for r in chunk_res {
                match r {
                    Ok(p) if p.takes.len() >= p.tasks.len() => pending.push(p),
                    Ok(p) => {
                        let _ = std::fs::remove_dir_all(&p.rec_dir);
                        parallel_ok = false;
                        break 'outer;
                    }
                    Err(_) => {
                        parallel_ok = false;
                        break 'outer;
                    }
                }
            }
        }
        if !parallel_ok {
            // два CS2 одновременно не сработали (бывает из-за Steam/драйвера) — чистим и пишем последовательно
            for p in &pending {
                let _ = std::fs::remove_dir_all(&p.rec_dir);
            }
            pending.clear();
            *done_rec.lock().unwrap() = 0.0;
        }
    }
    if !parallel_ok {
        for (sid, session) in &jobs {
            match run_one(sid, session, false, false) {
                Ok(p) => pending.push(p),
                Err(e) => {
                    for p in &pending {
                        let _ = std::fs::remove_dir_all(&p.rec_dir);
                    }
                    return Err(e);
                }
            }
        }
    }
    Ok(pending)
}

/// Закодировать ранее записанные сессии в клипы. progress(frac 0..1) — прогресс этапа кодирования.
pub fn encode_pending_sessions(
    highlights: &[Highlight],
    pending: Vec<PendingSession>,
    out_dir: &Path,
    quality: &str,
    progress: &(dyn Fn(f64, &str, &str) + Sync),
    effects: bool,
    fast_intermediate: bool,
    write_manifest: bool,
    kf: &crate::killfeed::KillfeedCtx,
) -> Result<Vec<ClipResult>, String> {
    let ffmpeg = paths::ffmpeg_exe();
    let ffprobe = paths::ffprobe_exe();
    let mut ordered: Vec<Highlight> = highlights.to_vec();
    ordered.sort_by(|a, b| b.score.cmp(&a.score).then(a.start_tick.cmp(&b.start_tick)));
    let sel_rank: HashMap<String, i64> = ordered.iter().enumerate().map(|(i, h)| (h.id.clone(), (i + 1) as i64)).collect();
    let enc_sec: HashMap<String, f64> = ordered.iter().map(|h| (h.id.clone(), (h.duration * 0.8).max(3.0))).collect();
    let total_weight: f64 = enc_sec.values().sum::<f64>().max(0.001);
    let done_weight = std::sync::Mutex::new(0.0f64);
    let report = |msg: &str, stage: &str| {
        let d = *done_weight.lock().unwrap();
        progress((d / total_weight).clamp(0.0, 0.995), stage, msg);
    };
    let mut results: Vec<ClipResult> = vec![];
    for p in pending {
        let session = &p.session;
        let tasks = &p.tasks;
        let takes = &p.takes;
        let mut session_sorted: Vec<&Highlight> = session.iter().collect();
        session_sorted.sort_by_key(|h| h.start_tick);
        for h in session_sorted {
            let rank = sel_rank.get(&h.id).copied().unwrap_or(0);
            report(&format!("Кодирую клип {} · {} · {} · раунд {}", rank, h.kind, h.player, h.round), "encode");
            let t_indices: Vec<usize> = tasks
                .iter()
                .enumerate()
                .filter(|(_, t)| t.hid == h.id)
                .map(|(i, _)| i)
                .collect();
            let mut pairs: Vec<(PathBuf, PathBuf)> = vec![];
            let mut ok = true;
            for ti in &t_indices {
                if let Some(pair) = takes.get(ti) {
                    pairs.push(pair.clone());
                } else {
                    ok = false;
                }
            }
            let fname = format!("{:02}_{}.mp4", rank, h.id);
            let player_folder = crate::demo::safe_folder(&h.player);
            let rel_file = format!("{}/{}", player_folder, fname);
            let out_file = out_dir.join(&player_folder).join(&fname);
            if let Some(parent) = out_file.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            // Кодируем во временный файл и подменяем готовый клип только после успеха:
            // при перерезании старый клип остаётся целым, если запись/кодирование не удались.
            let tmp_file = out_file.with_file_name(format!("_enc_{}_{}", uuid_like(), fname));
            let (mut ok2, mut vdur, mut err) = (false, None, String::new());
            if ok && !pairs.is_empty() {
                let (a, b, c) = encode_clip(&ffmpeg, &ffprobe, &pairs, &tmp_file, quality, h, effects, fast_intermediate, kf);
                if a {
                    match std::fs::rename(&tmp_file, &out_file) {
                        Ok(_) => {
                            ok2 = true;
                            vdur = b;
                        }
                        Err(e) => {
                            err = format!("Не заменить клип {}: {}", fname, e);
                            let _ = std::fs::remove_file(&tmp_file);
                        }
                    }
                } else {
                    err = c;
                    let _ = std::fs::remove_file(&tmp_file);
                }
            } else {
                err = "нет take-файлов".into();
            }
            ok = ok2;
            let expected = h.duration;
            let mut status = "ok".to_string();
            if !ok {
                status = "error".into();
                let d = *done_weight.lock().unwrap();
                progress((d / total_weight).clamp(0.0, 0.995), "error", &format!("Ошибка кодирования {}: {}", fname, err));
            } else if vdur.map(|d| (d - expected).abs() > 1.8).unwrap_or(true) {
                status = "warn".into();
            }
            if ok {
                let size_mb = round1(out_file.metadata().map(|m| m.len() as f64 / 1048576.0).unwrap_or(0.0));
                results.push(ClipResult {
                    id: h.id.clone(),
                    rank,
                    player: h.player.clone(),
                    round: h.round,
                    kind: h.kind.clone(),
                    file: Some(rel_file),
                    duration: vdur.map(|d| (d * 100.0).round() / 100.0),
                    expected_duration: expected,
                    size_mb,
                    status,
                    cut_seconds: h.cut_seconds,
                    segments: h.segments.len() as i64,
                    error: None,
                    pov1_file: None,
                    pov2_file: None,
                    pov2_player: None,
                });
            } else {
                results.push(ClipResult {
                    id: h.id.clone(),
                    rank,
                    player: h.player.clone(),
                    round: h.round,
                    kind: h.kind.clone(),
                    file: None,
                    duration: None,
                    expected_duration: expected,
                    size_mb: 0.0,
                    status: "error".into(),
                    cut_seconds: h.cut_seconds,
                    segments: h.segments.len() as i64,
                    error: Some(err),
                    pov1_file: None,
                    pov2_file: None,
                    pov2_player: None,
                });
            }
            *done_weight.lock().unwrap() += enc_sec.get(&h.id).copied().unwrap_or(1.0);
            report(&format!("Готово: {} · {} · раунд {}", h.kind, h.player, h.round), "encode");
        }
        let _ = std::fs::remove_dir_all(&p.rec_dir);
    }

    if write_manifest {
        let manifest_path = out_dir.join("manifest.json");
        let mut manifest: std::collections::BTreeMap<String, ClipResult> = read_manifest(out_dir);
        for r in &results {
            if r.file.is_some() && r.status != "error" {
                manifest.insert(r.id.clone(), r.clone());
            }
        }
        let text = serde_json::to_string_pretty(&manifest).unwrap_or_else(|_| "{}".into());
        std::fs::write(&manifest_path, text).map_err(|e| format!("Не записать manifest: {}", e))?;
    }
    Ok(results)
}

/// Записать выбранные хайлайты (POV каждого выбранного игрока) и закодировать в финальные клипы.
/// progress(frac 0..1, stage, message).
pub fn record_highlights(
    analysis: &Analysis,
    highlights: &[Highlight],
    out_dir: &Path,
    quality: &str,
    progress: &(dyn Fn(f64, &str, &str) + Sync),
    write_manifest: bool,
    effects: bool,
    fast_intermediate: bool,
    parallel: bool,
    kf: &crate::killfeed::KillfeedCtx,
) -> Result<Vec<ClipResult>, String> {
    if highlights.is_empty() {
        return Ok(vec![]);
    }
    let pending = record_takes_only(analysis, highlights, out_dir, &|f, s, m| progress(f * 0.5, s, m), parallel, kf.enabled)?;
    encode_pending_sessions(
        highlights,
        pending,
        out_dir,
        quality,
        &|f, s, m| progress(0.5 + f * 0.5, s, m),
        effects,
        fast_intermediate,
        write_manifest,
        kf,
    )
}

/// Второй POV для момента («как это видел противник»):
/// для смешной смерти — убийца (attacker), для остальных — жертва последнего кила.
/// В мультикиле (2K/3K/4K/ACE) это враг, который живёт весь момент и падает в финале,
/// поэтому его POV не переключается на других игроков в середине клипа;
/// для одиночного кила это единственная жертва.
pub fn second_pov_for(analysis: &Analysis, h: &Highlight) -> Option<Player> {
    let players = &analysis.meta.players;
    let by_sid = |sid: &str| players.iter().find(|p| p.steamid == sid && p.steamid != h.steamid).cloned();
    let by_name = |name: &str| {
        let nl = name.trim().to_lowercase();
        if nl.is_empty() {
            return None;
        }
        players.iter().find(|p| p.name.trim().to_lowercase() == nl && p.steamid != h.steamid).cloned()
    };
    if h.kind == "FUNNY" {
        if let Some(f) = &h.funny {
            if !f.attacker_steamid.is_empty() {
                if let Some(p) = by_sid(&f.attacker_steamid) {
                    return Some(p);
                }
            }
            if !f.attacker.trim().is_empty() {
                if let Some(p) = by_name(&f.attacker) {
                    return Some(p);
                }
            }
        }
        return None;
    }
    // последний кил по тику (жертва последнего кила)
    let k = h.kills.iter().max_by_key(|k| k.tick)?;
    if let Some(p) = by_name(&k.victim) {
        return Some(p);
    }
    None
}

/// Момент клипа (в секундах от начала), когда умирает второй игрок.
/// Нужен, чтобы заморозить его POV на последнем живом кадре: после смерти CS2 сам
/// переключает камеру на других игроков (или даёт чёрный экран), и в правой панели
/// оказывается уже не тот, чьё имя написано сверху.
pub fn opponent_death_time(h: &Highlight, opp: &Player) -> Option<f64> {
    if h.kind == "FUNNY" {
        return None;
    }
    let name = opp.name.trim().to_lowercase();
    let kill = h.kills.iter().filter(|k| k.victim.trim().to_lowercase() == name).max_by_key(|k| k.tick)?;
    let segs: Vec<[i64; 2]> = if h.segments.is_empty() { vec![[h.start_tick, h.end_tick]] } else { h.segments.clone() };
    let mut acc = 0.0;
    for seg in segs {
        let s = seg[0].max(3);
        let e = seg[1].max(s + 64);
        if kill.tick >= s && kill.tick <= e {
            return Some(acc + (kill.tick - s) as f64 / TICKRATE as f64);
        }
        acc += (e - s) as f64 / TICKRATE as f64;
    }
    None
}

/// Цель для правого POV: игрок, чей взгляд показываем, и когда он умирает.
/// Для мультикилов целей несколько (жертва каждого кила по порядку).
#[derive(Clone, Debug)]
pub struct PovTarget {
    pub player: Player,
    /// Секунда клипа, когда этот игрок умирает (None — для убийцы в FUNNY DEATH).
    pub death_time: Option<f64>,
    /// 1-based номер кила в хайлайте (для подписи «жертва N-го кила»).
    pub kill_no: usize,
}

/// Отрезок правого POV в таймлайне клипа.
#[derive(Clone, Debug)]
pub struct PovSlot {
    pub player: Player,
    pub target_idx: usize,
    pub kill_no: usize,
    /// Секунда клипа, с которой показывается этот POV.
    pub start: f64,
    /// Секунда клипа, на которой POV заканчивается (переключение / заморозка). None — до конца.
    pub end: Option<f64>,
    /// Секунда смерти этого игрока (для плашки «УБИТ» у последнего).
    pub death: Option<f64>,
}

/// Плашка в правой части дуэли: имя, подпись и момент, до которого она видна.
#[derive(Clone, Debug)]
pub struct DuelLabel {
    pub name: String,
    pub sub: String,
    pub until: Option<f64>,
}

/// Все жертвы килов хайлайта в хронологическом порядке (для FUNNY DEATH — убийца).
pub fn pov_targets_for(analysis: &Analysis, h: &Highlight) -> Vec<PovTarget> {
    let players = &analysis.meta.players;
    let by_sid = |sid: &str| players.iter().find(|p| p.steamid == sid && p.steamid != h.steamid).cloned();
    let by_name = |name: &str| {
        let nl = name.trim().to_lowercase();
        if nl.is_empty() {
            return None;
        }
        players.iter().find(|p| p.name.trim().to_lowercase() == nl && p.steamid != h.steamid).cloned()
    };
    if h.kind == "FUNNY" {
        if let Some(f) = &h.funny {
            if !f.attacker_steamid.is_empty() {
                if let Some(p) = by_sid(&f.attacker_steamid) {
                    return vec![PovTarget { player: p, death_time: None, kill_no: 0 }];
                }
            }
            if !f.attacker.trim().is_empty() {
                if let Some(p) = by_name(&f.attacker) {
                    return vec![PovTarget { player: p, death_time: None, kill_no: 0 }];
                }
            }
        }
        return vec![];
    }
    let mut kills = h.kills.clone();
    kills.sort_by_key(|k| k.tick);
    let mut out: Vec<PovTarget> = vec![];
    for (i, k) in kills.iter().enumerate() {
        let Some(p) = by_name(&k.victim) else { continue };
        if out.iter().any(|x| x.player.steamid == p.steamid) {
            continue;
        }
        let Some(t) = crate::fx::clip_time_for_tick(h, k.tick) else { continue };
        out.push(PovTarget { player: p, death_time: Some(t), kill_no: i + 1 });
    }
    out
}

/// Раскладка правого POV по таймлайну: жертва 1-го кила до её смерти, затем жертва 2-го и т.д.
/// Переключение происходит за 0.12 с до смерти текущей жертвы (чтобы CS2 не успел переключить
/// камеру после смерти); последняя жертва замирает на последнем живом кадре.
pub fn pov_slots(h: &Highlight, targets: &[PovTarget]) -> Vec<PovSlot> {
    if targets.is_empty() {
        return vec![];
    }
    if h.kind == "FUNNY" {
        let t = &targets[0];
        return vec![PovSlot { player: t.player.clone(), target_idx: 0, kill_no: 0, start: 0.0, end: None, death: None }];
    }
    let mut slots: Vec<PovSlot> = vec![];
    let mut cursor = 0.0f64;
    let n = targets.len();
    for (i, t) in targets.iter().enumerate() {
        let is_last = i + 1 == n;
        let cut = t.death_time.map(|d| (d - 0.12).max(0.05));
        if is_last {
            let end = cut.filter(|c| *c > cursor + 0.02);
            let death = if end.is_some() { t.death_time } else { None };
            slots.push(PovSlot { player: t.player.clone(), target_idx: i, kill_no: t.kill_no, start: cursor, end, death });
        } else if let Some(c) = cut {
            if c > cursor + 0.02 {
                slots.push(PovSlot { player: t.player.clone(), target_idx: i, kill_no: t.kill_no, start: cursor, end: Some(c), death: t.death_time });
                cursor = c;
            }
        }
    }
    if slots.is_empty() {
        if let Some(t) = targets.last() {
            slots.push(PovSlot { player: t.player.clone(), target_idx: 0, kill_no: t.kill_no, start: 0.0, end: None, death: None });
        }
    }
    slots
}

/// Запас в конце окна записи POV-жертвы (сек), чтобы после склейки точно хватило кадров до переключения.
pub const POV_WINDOW_PAD: f64 = 0.35;

/// Вырезать из сегментов хайлайта окно [start, end) в секундах таймлайна клипа (end=None — до конца).
pub fn slice_segments_to_window(h: &Highlight, start: f64, end: Option<f64>) -> Option<Vec<[i64; 2]>> {
    let segs: Vec<[i64; 2]> = if h.segments.is_empty() { vec![[h.start_tick, h.end_tick]] } else { h.segments.clone() };
    let mut acc = 0.0f64;
    let mut out: Vec<[i64; 2]> = vec![];
    for seg in segs {
        let s = seg[0].max(3);
        let e = seg[1].max(s + 64);
        let dur = (e - s) as f64 / TICKRATE as f64;
        let seg_a = acc;
        let seg_b = acc + dur;
        acc = seg_b;
        let take_a = start.max(seg_a);
        let take_b = end.unwrap_or(f64::MAX).min(seg_b);
        if take_b - take_a <= 0.002 {
            continue;
        }
        let ts = s + ((take_a - seg_a) * TICKRATE as f64).round() as i64;
        let te = s + ((take_b - seg_a) * TICKRATE as f64).round() as i64;
        let ts = ts.clamp(s, e);
        let te = te.clamp(s, e);
        if te - ts >= 2 {
            out.push([ts, te]);
        }
    }
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

/// Клон хайлайта для записи POV жертвы только на её окне (плюс небольшой запас в конце).
/// Экономит реальное время записи и размер временного клипа; итоговая склейка всё равно
/// обрезает фрагмент ровно по таймлайну. Для FUNNY DEATH пишется весь клип убийцы.
pub fn pov_clone_for_slot(h: &Highlight, opp: &Player, idx: usize, slot: &PovSlot) -> Option<Highlight> {
    let mut c = opponent_clone(h, opp, idx);
    if h.kind == "FUNNY" {
        return Some(c);
    }
    let end = slot.end.map(|e| e + POV_WINDOW_PAD);
    let segs = slice_segments_to_window(h, slot.start.max(0.0), end)?;
    c.start_tick = segs[0][0];
    c.end_tick = segs[segs.len() - 1][1];
    c.segments = segs;
    Some(c)
}

/// Копия хайлайта для записи POV одного из противников (свой id-суффикс, steamid/ник).
pub fn opponent_clone(h: &Highlight, opp: &Player, idx: usize) -> Highlight {
    let mut c = h.clone();
    c.id = format!("{}__pov2_{}", h.id, idx);
    c.steamid = opp.steamid.clone();
    c.player = opp.name.clone();
    c.team = opp.team.clone();
    c
}

/// Собрать единый правый POV-поток из клипов жертв: отрезки идут встык по расписанию,
/// последний при смерти замирает (tpad) до длины основного клипа.
pub fn compose_pov_sequence(
    inputs: &[(&Path, &PovSlot)],
    out_file: &Path,
    clip_duration: f64,
    quality: &str,
    killfeed: Option<(&Highlight, &crate::killfeed::KillfeedCtx)>,
) -> Result<(), String> {
    if inputs.is_empty() {
        return Err("нет POV-фрагментов".into());
    }
    let ffmpeg = paths::ffmpeg_exe();
    let out_abs = std::path::absolute(out_file).unwrap_or_else(|_| out_file.to_path_buf());
    if let Some(parent) = out_abs.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let kf_rows = match killfeed {
        Some((h, ctx)) if ctx.enabled => crate::killfeed::rows_for(h, ctx),
        _ => Vec::new(),
    };
    let kf_assets = if kf_rows.is_empty() {
        None
    } else {
        let base_dir = out_abs.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| out_abs.clone());
        crate::killfeed::KillfeedAssets::prepare(&kf_rows, &base_dir)
    };
    let freeze = inputs.last().map(|(_, s)| s.end.is_some() && s.death.is_some()).unwrap_or(false);
    let mut last_err = String::new();
    let attempts = video_attempts(quality);
    // сначала пробуем с звуком жертв, при отсутствии аудиодорожек — без звука
    for with_audio in [true, false] {
        let mut parts: Vec<String> = Vec::new();
        let mut concat_in = String::new();
        for (i, (_, slot)) in inputs.iter().enumerate() {
            let start = slot.start.max(0.0);
            let end = slot.end.map(|e| e.max(start + 0.01));
            let vf = match end {
                Some(e) => format!("trim=start={:.3}:end={:.3},setpts=PTS-STARTPTS", start, e),
                None => format!("trim=start={:.3},setpts=PTS-STARTPTS", start),
            };
            parts.push(format!("[{}:v]{}[v{}]", i, vf, i));
            concat_in.push_str(&format!("[v{}]", i));
            if with_audio {
                let af = match end {
                    Some(e) => format!("atrim=start={:.3}:end={:.3},asetpts=PTS-STARTPTS", start, e),
                    None => format!("atrim=start={:.3},asetpts=PTS-STARTPTS", start),
                };
                parts.push(format!("[{}:a]{}[a{}]", i, af, i));
                concat_in.push_str(&format!("[a{}]", i));
            }
        }
        let n = inputs.len();
        if with_audio {
            parts.push(format!("{}concat=n={}:v=1:a=1[catv][cata]", concat_in, n));
            if freeze {
                parts.push("[catv]tpad=stop_mode=clone:stop_duration=30[vout]".into());
                parts.push("[cata]apad[aout]".into());
            } else {
                parts.push("[catv]null[vout]".into());
                parts.push("[cata]anull[aout]".into());
            }
        } else {
            parts.push(format!("{}concat=n={}:v=1:a=0[catv]", concat_in, n));
            if freeze {
                parts.push("[catv]tpad=stop_mode=clone:stop_duration=30[vout]".into());
            } else {
                parts.push("[catv]null[vout]".into());
            }
        }
        let mut video_label = "[vout]".to_string();
        if let Some(assets) = &kf_assets {
            let (chain, last) = assets.filter_chain("[vout]", inputs.len(), "kfc");
            parts.extend(chain);
            video_label = last;
        }
        let abs = |p: &Path| -> PathBuf {
            if p.is_absolute() {
                p.to_path_buf()
            } else {
                std::env::current_dir().map(|c| c.join(p)).unwrap_or_else(|_| p.to_path_buf())
            }
        };
        for vargs in &attempts {
            let mut cmd = Command::new(&ffmpeg);
            cmd.args(["-y", "-v", "error"]);
            for (f, _) in inputs {
                cmd.arg("-i").arg(abs(f));
            }
            if let Some(assets) = &kf_assets {
                for p in &assets.inputs {
                    cmd.arg("-i").arg(abs(p));
                }
            }
            cmd.args(["-filter_complex", &parts.join(";"), "-map", &video_label]);
            if with_audio {
                cmd.args(["-map", "[aout]"]);
            }
            for a in vargs {
                cmd.arg(a);
            }
            if with_audio {
                for a in audio_args(quality) {
                    cmd.arg(a);
                }
            }
            if clip_duration.is_finite() && clip_duration > 0.1 {
                cmd.arg("-t").arg(format!("{:.3}", clip_duration));
            }
            cmd.args(["-movflags", "+faststart"]).arg(&out_abs);
            if let Some(assets) = &kf_assets {
                cmd.current_dir(&assets.dir);
            }
            hidden(&mut cmd);
            let res = cmd.output();
            let ok = res.as_ref().map(|o| o.status.success()).unwrap_or(false)
                && out_abs.exists()
                && out_abs.metadata().map(|m| m.len()).unwrap_or(0) > 1000;
            if ok {
                if let Some(assets) = &kf_assets {
                    let _ = std::fs::remove_dir_all(&assets.dir);
                }
                return Ok(());
            }
            last_err = match &res {
                Ok(o) => String::from_utf8_lossy(&o.stderr).chars().take(300).collect(),
                Err(e) => format!("ffmpeg: {}", e),
            };
            let _ = std::fs::remove_file(&out_abs);
        }
    }
    if let Some(assets) = &kf_assets {
        let _ = std::fs::remove_dir_all(&assets.dir);
    }
    Err(format!("POV-последовательность не собралась: {}", last_err))
}

/// Склейка 2 POV: два 16:9 POV рядом на холсте 1920×1080 с плашками в стиле ARENA.
/// opp_file — уже готовый правый POV-поток (compose_pov_sequence): с переключением жертв
/// и заморозкой после смерти последней. last_death — секунда смерти последней жертвы:
/// с неё на правой панели появляется плашка «УБИТ / POV противника завершён».
/// right_labels — динамические плашки справа (имя/подпись меняются при переключении).
#[allow(clippy::too_many_arguments)]
pub fn make_duel(
    main_file: &Path,
    opp_file: &Path,
    out_file: &Path,
    quality: &str,
    name_left: &str,
    sub_left: &str,
    right_labels: &[DuelLabel],
    last_death: Option<f64>,
    top_label: &str,
    bottom_label: &str,
) -> Result<Option<f64>, String> {
    let ffmpeg = paths::ffmpeg_exe();
    let ffprobe = paths::ffprobe_exe();
    let Some(parent) = out_file.parent() else { return Err("нет папки для дуэли".into()); };
    let tmp = parent.join(format!("_duel_{}", uuid_like()));
    std::fs::create_dir_all(&tmp).map_err(|e| format!("Не создать {}: {}", tmp.display(), e))?;
    // шрифт с кириллицей кладём рядом (чтобы не возиться с экранированием путей в drawtext)
    let mut font_ok = false;
    for cand in [r"C:\Windows\Fonts\arialbd.ttf", r"C:\Windows\Fonts\segoeuib.ttf", r"C:\Windows\Fonts\arial.ttf"] {
        let p = Path::new(cand);
        if p.exists() && std::fs::copy(p, tmp.join("fontbold.ttf")).is_ok() {
            font_ok = true;
            break;
        }
    }
    let run = (|| -> Result<Option<f64>, String> {
        if !font_ok {
            return Err("не найден шрифт для плашек".into());
        }
        let texts: [(&str, &str); 7] = [
            ("t_top.txt", top_label),
            ("t_name1.txt", name_left),
            ("t_sub1.txt", sub_left),
            ("t_bot.txt", bottom_label),
            ("t_brand.txt", "HAYLAYTCS · ARENA"),
            ("t_killed.txt", "УБИТ"),
            ("t_killed2.txt", "POV противника завершён"),
        ];
        for (f, v) in texts {
            std::fs::write(tmp.join(f), v).map_err(|e| format!("Не записать {}: {}", f, e))?;
        }
        let dt = |name: &str, size: u32, color: &str, x: &str, y: &str| -> String {
            format!("drawtext=fontfile=fontbold.ttf:textfile={}:expansion=none:fontsize={}:fontcolor={}:x={}:y={}", name, size, color, x, y)
        };
        let overlay_on = last_death.filter(|t| t.is_finite() && *t > 0.3);
        let kill_overlay = match overlay_on {
            Some(t) => {
                let t3 = format!("{:.3}", t);
                format!(
                    ",drawbox=x=960:y=270:w=960:h=540:color=black@0.58:t=fill:enable='gte(t,{t3})',\
                     drawtext=fontfile=fontbold.ttf:textfile=t_killed.txt:expansion=none:fontsize=64:fontcolor=0xff5c5c:x=960+(960-text_w)/2:y=270+(540-text_h)/2-18:enable='gte(t,{t3})',\
                     drawtext=fontfile=fontbold.ttf:textfile=t_killed2.txt:expansion=none:fontsize=26:fontcolor=0xf1f5f8:x=960+(960-text_w)/2:y=270+(540-text_h)/2+58:enable='gte(t,{t3})'"
                )
            }
            None => String::new(),
        };
        // динамические плашки справа: имя и подпись текущей жертвы
        let labels: Vec<DuelLabel> = if right_labels.is_empty() {
            vec![DuelLabel { name: "Противник".into(), sub: String::new(), until: None }]
        } else {
            right_labels.to_vec()
        };
        let mut right_header = String::new();
        let mut start = 0.0f64;
        for (i, lab) in labels.iter().enumerate() {
            std::fs::write(tmp.join(format!("t_name2_{}.txt", i)), &lab.name).map_err(|e| format!("Не записать имя {}: {}", i, e))?;
            std::fs::write(tmp.join(format!("t_sub2_{}.txt", i)), &lab.sub).map_err(|e| format!("Не записать подпись {}: {}", i, e))?;
            let en = match lab.until {
                Some(u) if start > 0.001 => format!(":enable='gte(t,{:.3})*lt(t,{:.3})'", start, u),
                Some(u) => format!(":enable='lt(t,{:.3})'", u),
                None if start > 0.001 => format!(":enable='gte(t,{:.3})'", start),
                None => String::new(),
            };
            right_header.push_str(&format!(
                ",drawtext=fontfile=fontbold.ttf:textfile=t_name2_{}.txt:expansion=none:fontsize=64:fontcolor=0xff5c5c:x=988:y=108{}",
                i, en
            ));
            right_header.push_str(&format!(
                ",drawtext=fontfile=fontbold.ttf:textfile=t_sub2_{}.txt:expansion=none:fontsize=28:fontcolor=0x93a1b0:x=988:y=190{}",
                i, en
            ));
            if let Some(u) = lab.until {
                start = u;
            }
        }
        let dt_top = dt("t_top.txt", 28, "0xf1f5f8", "(w-text_w)/2", "36");
        let dt_name1 = dt("t_name1.txt", 64, "0xc9ff2f", "28", "108");
        let dt_sub1 = dt("t_sub1.txt", 28, "0x93a1b0", "28", "190");
        let dt_bot = dt("t_bot.txt", 36, "0xf1f5f8", "(w-text_w)/2", "844");
        let dt_brand = dt("t_brand.txt", 22, "0xc9ff2f", "(w-text_w)/2", "914");
        let fc = format!(
            "[0:v]scale=960:540:flags=lanczos,pad=960:1080:0:270:color=0x0b0e13[a];\
             [1:v]scale=960:540:flags=lanczos,pad=960:1080:0:270:color=0x0b0e13[b];\
             [a][b]hstack=inputs=2[base];\
             [base]drawbox=x=0:y=264:w=960:h=6:color=0xc9ff2f@1:t=fill,\
             drawbox=x=960:y=264:w=960:h=6:color=0xff5c5c@1:t=fill,\
             drawbox=x=0:y=810:w=960:h=6:color=0xc9ff2f@1:t=fill,\
             drawbox=x=960:y=810:w=960:h=6:color=0xff5c5c@1:t=fill,{dt_top},{dt_name1},{dt_sub1}{right_header},{dt_bot},{dt_brand}{kill_overlay}[outv]",
        );
        let attempts = video_attempts(quality);
        let mut last_err = String::new();
        for vargs in &attempts {
            let mut cmd = Command::new(&ffmpeg);
            cmd.current_dir(&tmp);
            cmd.args(["-y", "-v", "error", "-i"]);
            cmd.arg(main_file);
            cmd.arg("-i").arg(opp_file);
            cmd.args(["-filter_complex", &fc, "-map", "[outv]", "-map", "0:a:0?"]);
            if !vargs.iter().any(|a| a == "-pix_fmt") {
                cmd.args(["-pix_fmt", "yuv420p"]);
            }
            for a in vargs {
                cmd.arg(a);
            }
            for a in audio_args(quality) {
                cmd.arg(a);
            }
            cmd.arg("-shortest");
            cmd.args(["-movflags", "+faststart"]).arg(out_file);
            hidden(&mut cmd);
            let out = cmd.output().map_err(|e| format!("ffmpeg: {}", e))?;
            if out.status.success() && out_file.exists() && out_file.metadata().map(|m| m.len()).unwrap_or(0) >= 1000 {
                return Ok(ffprobe_duration(&ffprobe, out_file));
            }
            let err = String::from_utf8_lossy(&out.stderr);
            last_err = err.chars().take(400).collect();
            let _ = std::fs::remove_file(out_file);
        }
        Err(last_err)
    })();
    let _ = std::fs::remove_dir_all(&tmp);
    run
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pl(sid: &str, name: &str) -> Player {
        Player { steamid: sid.into(), name: name.into(), team: "T".into() }
    }

    fn kill(tick: i64, victim: &str) -> Kill {
        Kill { tick, victim: victim.into(), victim_steamid: String::new(), weapon: "M4A4".into(), weapon_raw: "m4a4".into(), tags: vec![] }
    }

    fn hl(kind: &str, steamid: &str, player: &str, kills: Vec<Kill>, segments: Vec<[i64; 2]>) -> Highlight {
        Highlight {
            id: "h1".into(),
            round: 17,
            player: player.into(),
            steamid: steamid.into(),
            team: "T".into(),
            kind: kind.into(),
            category: "multi".into(),
            reasons: vec!["multi".into()],
            kills_count: kills.len() as i64,
            kills,
            tags: vec![],
            score: 80,
            segments: segments.clone(),
            start_tick: segments.first().map(|s| s[0]).unwrap_or(0),
            end_tick: segments.last().map(|s| s[1]).unwrap_or(0),
            first_kill_tick: 0,
            last_kill_tick: 0,
            round_end_tick: 0,
            round_winner: "CT".into(),
            clutch: 0,
            defuse_tick: 0,
            funny: None,
            start_clock: String::new(),
            end_clock: String::new(),
            duration: 28.2,
            cut_seconds: 29.3,
            rank: 0,
        }
    }

    fn analysis(players: Vec<Player>) -> Analysis {
        Analysis {
            meta: Meta {
                demo: "demo.dem".into(),
                map: "de_mirage".into(),
                server: "test".into(),
                tickrate: 64,
                rounds: 20,
                knife_round: false,
                score: Score { ct: 11, t: 8 },
                total_kills: 10,
                rules: Rules { pre: 5.0, post: 3.5, cut_gap: 10.0, cut_after: 4.0, cut_before: 5.0 },
                players,
            },
            highlights: vec![],
        }
    }

    #[test]
    fn second_pov_takes_last_kill_victim_for_multi_kill() {
        let players = vec![pl("1", "ka1awist"), pl("2", "-LeMaZ-"), pl("3", "p1ac3o"), pl("4", "Twilexxx")];
        let a = analysis(players);
        let h = hl(
            "4K",
            "1",
            "ka1awist",
            vec![kill(96789, "-LeMaZ-"), kill(98009, "p1ac3o"), kill(98121, "p1ac3o"), kill(99926, "Twilexxx")],
            vec![[96469, 97045], [97689, 98377], [99606, 100150]],
        );
        let opp = second_pov_for(&a, &h).expect("opponent");
        assert_eq!(opp.name, "Twilexxx");
        assert_eq!(opp.steamid, "4");
    }

    #[test]
    fn second_pov_single_kill_and_funny() {
        let players = vec![pl("1", "ka1awist"), pl("4", "Twilexxx"), pl("5", "attacker")];
        let a = analysis(players);
        let single = hl("OPENING", "1", "ka1awist", vec![kill(9103, "Twilexxx")], vec![[8783, 9327]]);
        assert_eq!(second_pov_for(&a, &single).unwrap().name, "Twilexxx");
        let mut funny = hl("FUNNY", "1", "ka1awist", vec![], vec![[100, 700]]);
        funny.funny = Some(Funny { attacker: "attacker".into(), attacker_steamid: "5".into(), weapon: "HE".into(), weapon_raw: "hegrenade".into(), tags: vec![] });
        assert_eq!(second_pov_for(&a, &funny).unwrap().name, "attacker");
        let defuse = hl("DEFUSE", "1", "ka1awist", vec![], vec![[100, 700]]);
        assert!(second_pov_for(&a, &defuse).is_none());
    }

    #[test]
    fn opponent_death_time_matches_jump_cut_and_single() {
        let tw = pl("4", "Twilexxx");
        let h = hl(
            "4K",
            "1",
            "ka1awist",
            vec![kill(96789, "-LeMaZ-"), kill(98009, "p1ac3o"), kill(98121, "p1ac3o"), kill(99926, "Twilexxx")],
            vec![[96469, 97045], [97689, 98377], [99606, 100150]],
        );
        // 9.0 + 10.75 + 5.0 = 24.75 c — за 3.425 c до конца 28.175 c
        let t = opponent_death_time(&h, &tw).expect("death");
        assert!((t - 24.75).abs() < 1e-9, "got {t}");

        let single = hl("OPENING", "1", "ka1awist", vec![kill(9103, "Twilexxx")], vec![[8783, 9327]]);
        let t1 = opponent_death_time(&single, &tw).expect("death single");
        assert!((t1 - 5.0).abs() < 1e-9, "got {t1}");

        let funny = hl("FUNNY", "1", "ka1awist", vec![], vec![[100, 700]]);
        assert!(opponent_death_time(&funny, &tw).is_none());
    }

    #[test]
    fn pov_targets_and_slots_switch_on_every_kill() {
        let players = vec![
            pl("1", "ka1awist"),
            pl("2", "-LeMaZ-"),
            pl("3", "p1ac3o"),
            pl("4", "FIZLGAMING"),
            pl("5", "Twilexxx"),
        ];
        let a = analysis(players);
        // реальные тайминги r17_ka1awist_4k: килы на 5.0, 14.0, 15.75, 24.75 с
        let h = hl(
            "4K",
            "1",
            "ka1awist",
            vec![
                kill(96789, "-LeMaZ-"),
                kill(98009, "p1ac3o"),
                kill(98121, "FIZLGAMING"),
                kill(99926, "Twilexxx"),
            ],
            vec![[96469, 97045], [97689, 98377], [99606, 100150]],
        );
        let ts = pov_targets_for(&a, &h);
        let names: Vec<&str> = ts.iter().map(|t| t.player.name.as_str()).collect();
        assert_eq!(names, vec!["-LeMaZ-", "p1ac3o", "FIZLGAMING", "Twilexxx"]);
        let deaths: Vec<f64> = ts.iter().map(|t| t.death_time.unwrap()).collect();
        for (got, want) in deaths.iter().zip([5.0, 14.0, 15.75, 24.75]) {
            assert!((got - want).abs() < 1e-6, "death {got} != {want}");
        }
        assert_eq!(ts.iter().map(|t| t.kill_no).collect::<Vec<_>>(), vec![1, 2, 3, 4]);

        let slots = pov_slots(&h, &ts);
        assert_eq!(slots.len(), 4);
        assert_eq!(slots.iter().map(|s| s.player.name.as_str()).collect::<Vec<_>>(), vec!["-LeMaZ-", "p1ac3o", "FIZLGAMING", "Twilexxx"]);
        assert_eq!(slots.iter().map(|s| s.start).collect::<Vec<_>>(), vec![0.0, 4.88, 13.88, 15.63]);
        assert_eq!(slots.iter().map(|s| s.end.unwrap()).collect::<Vec<_>>(), vec![4.88, 13.88, 15.63, 24.63]);
        assert_eq!(slots.last().unwrap().death, Some(24.75));
        assert_eq!(slots[0].end, Some(4.88));

        // одиночный кил — один слот до смерти
        let single = hl("OPENING", "1", "ka1awist", vec![kill(9103, "Twilexxx")], vec![[8783, 9327]]);
        let st = pov_targets_for(&a, &single);
        assert_eq!(st.len(), 1);
        let ss = pov_slots(&single, &st);
        assert_eq!(ss.len(), 1);
        assert_eq!(ss[0].start, 0.0);
        assert_eq!(ss[0].end, Some(4.88));
        assert_eq!(ss[0].death, Some(5.0));

        // смешная смерть — один POV убийцы без заморозки
        let mut funny = hl("FUNNY", "1", "ka1awist", vec![], vec![[100, 700]]);
        funny.funny = Some(Funny { attacker: "attacker".into(), attacker_steamid: "9".into(), weapon: "HE".into(), weapon_raw: "hegrenade".into(), tags: vec![] });
        let players2 = vec![pl("1", "ka1awist"), pl("9", "attacker")];
        let a2 = analysis(players2);
        let ft = pov_targets_for(&a2, &funny);
        assert_eq!(ft.len(), 1);
        let fs = pov_slots(&funny, &ft);
        assert_eq!(fs.len(), 1);
        assert_eq!(fs[0].end, None);
        assert_eq!(fs[0].death, None);

        // дубликат жертвы не создаёт второй проход
        let dup = hl("2K", "1", "ka1awist", vec![kill(96789, "-LeMaZ-"), kill(97000, "-LeMaZ-")], vec![[96469, 97100]]);
        assert_eq!(pov_targets_for(&a, &dup).len(), 1);

        // окно записи жертвы: второй слот 4.88..13.88 (+ запас 0.35) режется по двум сегментам
        let p1 = pl("3", "p1ac3o");
        let clone = pov_clone_for_slot(&h, &p1, 1, &slots[1]).expect("clone window");
        assert_eq!(clone.id, "h1__pov2_1");
        assert_eq!(clone.player, "p1ac3o");
        assert_eq!(clone.segments.len(), 2, "segments: {:?}", clone.segments);
        let dur: f64 = clone.segments.iter().map(|s| (s[1] - s[0]) as f64 / 64.0).sum();
        assert!((dur - (9.0 + POV_WINDOW_PAD)).abs() < 0.06, "window dur {dur}");
        assert_eq!(clone.start_tick, clone.segments[0][0]);
        assert_eq!(clone.end_tick, clone.segments[1][1]);
        assert!(clone.segments[0][0] > 96469, "window must not start at clip start");
        // смешная смерть — пишется весь клип убийцы
        let players2 = vec![pl("1", "ka1awist"), pl("9", "attacker")];
        let a2 = analysis(players2);
        let mut funny = hl("FUNNY", "1", "ka1awist", vec![], vec![[100, 700], [900, 1200]]);
        funny.funny = Some(Funny { attacker: "attacker".into(), attacker_steamid: "9".into(), weapon: "HE".into(), weapon_raw: "hegrenade".into(), tags: vec![] });
        let ft = pov_targets_for(&a2, &funny);
        let fs = pov_slots(&funny, &ft);
        let fc = pov_clone_for_slot(&funny, &pl("9", "attacker"), 0, &fs[0]).expect("funny clone");
        assert_eq!(fc.segments, vec![[100, 700], [900, 1200]]);
        assert!(fast_intermediate_video_args().contains(&"veryfast"));
        assert!(fast_intermediate_video_args().contains(&"10"));
    }
}

#[cfg(test)]
mod fx_encode_tests {
    use super::*;
    use std::process::Command;

    fn hl_with_kills(segments: Vec<[i64; 2]>, kills: Vec<Kill>) -> Highlight {
        Highlight {
            id: "fx_test".into(),
            round: 2,
            player: "tester".into(),
            steamid: "1".into(),
            team: "T".into(),
            kind: "2K".into(),
            category: "multi".into(),
            reasons: vec!["multi".into()],
            kills_count: kills.len() as i64,
            kills,
            tags: vec![],
            score: 100,
            segments: segments.clone(),
            start_tick: segments[0][0],
            end_tick: segments.last().unwrap()[1],
            first_kill_tick: 0,
            last_kill_tick: 0,
            round_end_tick: 0,
            round_winner: "T".into(),
            clutch: 0,
            defuse_tick: 0,
            funny: None,
            start_clock: String::new(),
            end_clock: String::new(),
            duration: 4.0,
            cut_seconds: 0.0,
            rank: 0,
        }
    }

    #[test]
    fn encode_clip_fx_filters_smoke() {
        let ffmpeg = paths::ffmpeg_exe();
        let ffprobe = paths::ffprobe_exe();
        if !ffmpeg.exists() || !ffprobe.exists() {
            return; // тулчейн не установлен — тест пропускаем
        }
        let dir = std::env::temp_dir().join(format!("hltc_fx_smoke_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut takes = Vec::new();
        for i in 0..2 {
            let v = dir.join(format!("take{i}.mp4"));
            let adir = dir.join(format!("take{i}"));
            std::fs::create_dir_all(&adir).unwrap();
            let a = adir.join("audio.wav");
            let st = Command::new(&ffmpeg)
                .args(["-y", "-v", "error", "-f", "lavfi", "-i", "color=c=black:s=320x180:r=30:d=2", "-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p"])
                .arg(&v)
                .status()
                .unwrap();
            assert!(st.success(), "ffmpeg video gen failed");
            // тишина в игровом аудио: если в out_fx появится звук — значит озвучка реально подмешалась
            let st = Command::new(&ffmpeg)
                .args(["-y", "-v", "error", "-f", "lavfi", "-i", "anullsrc=channel_layout=stereo:sample_rate=48000", "-t", "2", "-c:a", "pcm_s16le"])
                .arg(&a)
                .status()
                .unwrap();
            assert!(st.success(), "ffmpeg audio gen failed");
            takes.push((v, a));
        }
        // сегменты по 2 с; килы на 1.0 с (HS) и 3.0 с (HS + double kill)
        let h = hl_with_kills(
            vec![[0, 128], [200, 328]],
            vec![
                Kill { tick: 64, victim: "a".into(), victim_steamid: String::new(), weapon: "M4A4".into(), weapon_raw: "m4a4".into(), tags: vec!["HS".into()] },
                Kill { tick: 264, victim: "b".into(), victim_steamid: String::new(), weapon: "M4A4".into(), weapon_raw: "m4a4".into(), tags: vec!["HS".into()] },
            ],
        );
        let out_fx = dir.join("out_fx.mp4");
        let (ok, dur, err) = encode_clip(&ffmpeg, &ffprobe, &takes, &out_fx, "h264", &h, true, false, &crate::killfeed::KillfeedCtx::default());
        assert!(ok, "encode_clip with fx failed: {err}");
        let dur = dur.unwrap_or(0.0);
        assert!((dur - 4.0).abs() < 0.4, "unexpected duration {dur}");
        assert!(out_fx.exists() && out_fx.metadata().unwrap().len() > 2000);
        // без эффектов — прежний путь (n=2 concat без фильтров вспышек/озвучки) тоже работает
        let out_plain = dir.join("out_plain.mp4");
        let (ok2, _, err2) = encode_clip(&ffmpeg, &ffprobe, &takes, &out_plain, "h264", &h, false, false, &crate::killfeed::KillfeedCtx::default());
        assert!(ok2, "encode_clip plain failed: {err2}");
        // в out_fx звук должен появиться из озвучки (базовое аудио — тишина), в out_plain — остаться тишиной
        let vol = Command::new(&ffmpeg).args(["-hide_banner", "-i"]).arg(&out_fx).args(["-af", "volumedetect", "-vn", "-f", "null", "-"]).output().unwrap();
        let txt = String::from_utf8_lossy(&vol.stderr);
        let maxv: f64 = txt.lines().find_map(|l| l.split("max_volume:").nth(1)).and_then(|s| s.trim().split(" dB").next()).and_then(|s| s.parse().ok()).unwrap_or(-99.0);
        assert!(maxv > -40.0, "sfx voice not mixed (silent base): max_volume={maxv}");
        let vol2 = Command::new(&ffmpeg).args(["-hide_banner", "-i"]).arg(&out_plain).args(["-af", "volumedetect", "-vn", "-f", "null", "-"]).output().unwrap();
        let txt2 = String::from_utf8_lossy(&vol2.stderr);
        let maxv2: f64 = txt2.lines().find_map(|l| l.split("max_volume:").nth(1)).and_then(|s| s.trim().split(" dB").next()).and_then(|s| s.parse().ok()).unwrap_or(0.0);
        assert!(maxv2 < -50.0, "plain clip unexpectedly has sfx: max_volume={maxv2}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod pov_sequence_tests {
    use super::*;
    use std::process::Command;

    fn make_clip(ffmpeg: &Path, file: &Path, color: &str, dur: f64) {
        let d = format!("{}", dur);
        let st = Command::new(ffmpeg)
            .args(["-y", "-v", "error", "-f", "lavfi", "-i", &format!("color=c={}:s=320x180:r=30:d={}", color, d)])
            .args(["-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000"])
            .args(["-t", &d, "-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p", "-c:a", "aac", "-shortest"])
            .arg(file)
            .status()
            .unwrap();
        assert!(st.success(), "ffmpeg gen {color} failed");
    }

    fn pixel_at(ffmpeg: &Path, file: &Path, t: f64) -> (u8, u8, u8) {
        let out = Command::new(ffmpeg)
            .args(["-v", "error", "-ss", &format!("{:.2}", t), "-i"])
            .arg(file)
            .args(["-frames:v", "1", "-vf", "scale=1:1", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
            .output()
            .unwrap();
        assert!(out.status.success(), "frame at {t}: {}", String::from_utf8_lossy(&out.stderr));
        assert!(out.stdout.len() >= 3, "no pixel at {t}");
        (out.stdout[0], out.stdout[1], out.stdout[2])
    }

    fn slot(name: &str, idx: usize, start: f64, end: Option<f64>, death: Option<f64>) -> PovSlot {
        PovSlot {
            player: Player { steamid: format!("{}", idx + 2), name: name.into(), team: "CT".into() },
            target_idx: idx,
            kill_no: idx + 1,
            start,
            end,
            death,
        }
    }

    #[test]
    fn compose_switches_right_pov_and_make_duel_smoke() {
        let ffmpeg = paths::ffmpeg_exe();
        let ffprobe = paths::ffprobe_exe();
        if !ffmpeg.exists() || !ffprobe.exists() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("hltc_pov_seq_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let main = dir.join("main.mp4");
        let red = dir.join("red.mp4");
        let blue = dir.join("blue.mp4");
        let yellow = dir.join("yellow.mp4");
        make_clip(&ffmpeg, &main, "green", 6.0);
        make_clip(&ffmpeg, &red, "red", 6.0);
        make_clip(&ffmpeg, &blue, "blue", 6.0);
        make_clip(&ffmpeg, &yellow, "yellow", 6.0);
        let s0 = slot("V1", 0, 0.0, Some(2.0), Some(2.1));
        let s1 = slot("V2", 1, 2.0, Some(4.0), Some(4.1));
        let s2 = slot("V3", 2, 4.0, Some(5.0), Some(5.1));
        let inputs: Vec<(&Path, &PovSlot)> = vec![(&red, &s0), (&blue, &s1), (&yellow, &s2)];
        let right = dir.join("right_pov2.mp4");
        compose_pov_sequence(&inputs, &right, 6.0, "h264", None).expect("compose sequence");
        let dur = ffprobe_duration(&ffprobe, &right).unwrap_or(0.0);
        assert!((dur - 6.0).abs() < 0.35, "right duration {dur}");
        let (r, g, b) = pixel_at(&ffmpeg, &right, 1.0);
        assert!(r > 160 && g < 100 && b < 100, "t=1 expected red, got {r},{g},{b}");
        let (r, g, b) = pixel_at(&ffmpeg, &right, 3.0);
        assert!(b > 160 && r < 100 && g < 100, "t=3 expected blue, got {r},{g},{b}");
        let (r, g, b) = pixel_at(&ffmpeg, &right, 5.5);
        assert!(r > 160 && g > 160 && b < 100, "t=5.5 expected frozen yellow, got {r},{g},{b}");

        let labels = vec![
            DuelLabel { name: "V1".into(), sub: "POV противника · жертва 1-го кила".into(), until: Some(2.0) },
            DuelLabel { name: "V2".into(), sub: "POV противника · жертва 2-го кила".into(), until: Some(4.0) },
            DuelLabel { name: "V3".into(), sub: "POV противника · жертва 3-го кила".into(), until: None },
        ];
        let duel = dir.join("duel.mp4");
        let d2 = make_duel(&main, &right, &duel, "h264", "MainPlayer", "POV игрока", &labels, Some(5.1), "TOP · DE_TEST · ROUND 17", "de_test · 2 POV")
            .expect("make_duel");
        assert!(duel.exists() && duel.metadata().unwrap().len() > 3000);
        let ddur = d2.unwrap_or(0.0);
        assert!((ddur - 6.0).abs() < 0.4, "duel duration {ddur}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod quality_preset_tests {
    use super::*;
    use std::process::Command;

    fn probe_v(path: &Path) -> String {
        let ffprobe = paths::ffprobe_exe();
        let out = Command::new(&ffprobe)
            .args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=codec_name,pix_fmt,profile", "-of", "csv=p=0"])
            .arg(path)
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    fn mkcl(ffmpeg: &Path, file: &Path, color: &str, dur: f64) {
        let d = format!("{}", dur);
        let st = Command::new(ffmpeg)
            .args(["-y", "-v", "error", "-f", "lavfi", "-i", &format!("color=c={}:s=320x180:r=30:d={}", color, d)])
            .args(["-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000"])
            .args(["-t", &d, "-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p", "-c:a", "aac", "-shortest"])
            .arg(file)
            .status()
            .unwrap();
        assert!(st.success());
    }

    #[test]
    fn quality_keys_and_10bit_hevc_output() {
        for k in QUALITY_KEYS {
            assert_eq!(normalize_quality(k), k);
            assert!(!quality_label(k).is_empty());
        }
        assert_eq!(normalize_quality("unknown"), "hevc26");
        assert!(quality_label("hevc18").contains("HQ"));
        assert!(quality_label("hevc20_10").contains("10-bit"));
        assert!(quality_label("h264_17").contains("HQ"));
        assert!(quality_video_args("hevc20_10").contains(&"yuv420p10le"));
        assert!(quality_video_args("hevc18").contains(&"-crf"));
        assert!(quality_video_args("h264_17").windows(2).any(|w| w == ["-crf", "17"]));
        assert_eq!(audio_args("hevc20_10")[3], "192k");
        assert_eq!(audio_args("hevc26")[3], "128k");

        let ffmpeg = paths::ffmpeg_exe();
        if !ffmpeg.exists() || !paths::ffprobe_exe().exists() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("hltc_hq10_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let main = dir.join("main.mp4");
        let a = dir.join("a.mp4");
        let b = dir.join("b.mp4");
        mkcl(&ffmpeg, &main, "green", 2.0);
        mkcl(&ffmpeg, &a, "red", 2.0);
        mkcl(&ffmpeg, &b, "blue", 2.0);
        let s0 = PovSlot { player: Player { steamid: "2".into(), name: "V1".into(), team: "CT".into() }, target_idx: 0, kill_no: 1, start: 0.0, end: Some(1.0), death: Some(1.1) };
        let s1 = PovSlot { player: Player { steamid: "3".into(), name: "V2".into(), team: "CT".into() }, target_idx: 1, kill_no: 2, start: 1.0, end: Some(1.8), death: Some(1.9) };
        let right = dir.join("right_pov2.mp4");
        compose_pov_sequence(&[(&a, &s0), (&b, &s1)], &right, 2.0, "hevc20_10", None).expect("compose 10bit");
        let pv = probe_v(&right);
        assert!(pv.contains("hevc") && pv.contains("yuv420p10le"), "pov2 probe: {pv}");
        let labels = vec![
            DuelLabel { name: "V1".into(), sub: "POV противника · жертва 1-го кила".into(), until: Some(1.0) },
            DuelLabel { name: "V2".into(), sub: "POV противника · жертва 2-го кила".into(), until: None },
        ];
        let duel = dir.join("duel.mp4");
        make_duel(&main, &right, &duel, "hevc20_10", "Main", "POV игрока", &labels, Some(1.9), "TOP", "BOT").expect("duel 10bit");
        let dv = probe_v(&duel);
        assert!(dv.contains("hevc") && dv.contains("yuv420p10le"), "duel probe: {dv}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod killfeed_render_tests {
    use super::*;
    use std::process::Command;

    fn sample_hl() -> Highlight {
        Highlight {
            id: "kf_test".into(),
            round: 17,
            player: "ka1awist".into(),
            steamid: "1".into(),
            team: "T".into(),
            kind: "4K".into(),
            category: "multi".into(),
            reasons: vec!["multi".into()],
            kills_count: 4,
            kills: vec![
                Kill { tick: 64, victim: "-LeMaZ-".into(), victim_steamid: "2".into(), weapon: "AK-47".into(), weapon_raw: "ak47".into(), tags: vec![] },
                Kill { tick: 128, victim: "p1ac3o".into(), victim_steamid: "3".into(), weapon: "M4A1-S".into(), weapon_raw: "m4a1_silencer".into(), tags: vec!["HS".into()] },
                Kill { tick: 160, victim: "FIZLGAMING".into(), victim_steamid: "4".into(), weapon: "Desert Eagle".into(), weapon_raw: "deagle".into(), tags: vec!["HS".into()] },
                Kill { tick: 272, victim: "Twilexxx".into(), victim_steamid: "5".into(), weapon: "AWP".into(), weapon_raw: "awp".into(), tags: vec!["NS".into()] },
            ],
            tags: vec![],
            score: 100,
            segments: vec![[0, 307]],
            start_tick: 0,
            end_tick: 307,
            first_kill_tick: 64,
            last_kill_tick: 272,
            round_end_tick: 0,
            round_winner: "CT".into(),
            clutch: 0,
            defuse_tick: 0,
            funny: None,
            start_clock: String::new(),
            end_clock: String::new(),
            duration: 4.8,
            cut_seconds: 0.0,
            rank: 0,
        }
    }

    #[test]
    fn killfeed_overlay_renders_clean_and_removes_temp() {
        let ffmpeg = paths::ffmpeg_exe();
        let ffprobe = paths::ffprobe_exe();
        if !ffmpeg.exists() || !ffprobe.exists() {
            return;
        }
        let keep = std::env::var("HLTC_KF_PREVIEW").ok().map(PathBuf::from);
        let dir = keep.clone().unwrap_or_else(|| std::env::temp_dir().join(format!("hltc_kf_smoke_{}", std::process::id())));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let v = dir.join("take.mp4");
        let adir = dir.join("take");
        std::fs::create_dir_all(&adir).unwrap();
        let a = adir.join("audio.wav");
        let st = Command::new(&ffmpeg)
            .args(["-y", "-v", "error", "-f", "lavfi", "-i", "testsrc2=s=1920x1080:r=30:d=4.8", "-c:v", "libx264", "-preset", "ultrafast", "-crf", "22", "-pix_fmt", "yuv420p"])
            .arg(&v)
            .status()
            .unwrap();
        assert!(st.success(), "video gen failed");
        let st = Command::new(&ffmpeg)
            .args(["-y", "-v", "error", "-f", "lavfi", "-i", "anullsrc=channel_layout=stereo:sample_rate=48000", "-t", "4.8", "-c:a", "pcm_s16le"])
            .arg(&a)
            .status()
            .unwrap();
        assert!(st.success(), "audio gen failed");
        let h = sample_hl();
        let mut faceit = std::collections::HashMap::new();
        for (sid, lvl) in [("1", 10.0), ("2", 8.0), ("3", 7.0), ("4", 3.0), ("5", 10.0)] {
            faceit.insert(sid.to_string(), crate::killfeed::FaceitEntry { level: Some(lvl), source: Some("faceit".into()), ..Default::default() });
        }
        let players = vec![
            Player { steamid: "1".into(), name: "ka1awist".into(), team: "T".into() },
            Player { steamid: "2".into(), name: "-LeMaZ-".into(), team: "CT".into() },
            Player { steamid: "3".into(), name: "p1ac3o".into(), team: "CT".into() },
            Player { steamid: "4".into(), name: "FIZLGAMING".into(), team: "CT".into() },
            Player { steamid: "5".into(), name: "Twilexxx".into(), team: "CT".into() },
        ];
        let kf = crate::killfeed::KillfeedCtx::new(true, faceit, players);
        let out = dir.join("out_kf.mp4");
        let (ok, dur, err) = encode_clip(&ffmpeg, &ffprobe, &[(v, a)], &out, "h264", &h, false, false, &kf);
        assert!(ok, "killfeed render failed: {err}");
        assert!(dur.unwrap_or(0.0) > 4.0);
        assert!(out.metadata().unwrap().len() > 10000);
        // временная папка _kf_* удалена после кодирования
        let leftovers: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("_kf_")).collect();
        assert!(leftovers.is_empty(), "temp dirs left: {:?}", leftovers.iter().map(|e| e.file_name()).collect::<Vec<_>>());
        if keep.is_some() {
            for (t, name) in [(1.3, "frame_1.png"), (2.3, "frame_2.png"), (4.4, "frame_3.png")] {
                let _ = Command::new(&ffmpeg)
                    .args(["-y", "-v", "error", "-ss", &t.to_string(), "-i"])
                    .arg(&out)
                    .args(["-frames:v", "1"])
                    .arg(dir.join(name))
                    .status();
            }
        } else {
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}
