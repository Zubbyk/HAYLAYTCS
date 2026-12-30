//! Тихая запись: пока идёт нарезка, окно CS2 уводится за пределы экранов и прячется
//! (рендер при этом продолжается), звук игры глушится на уровне аудиосессии Windows
//! (запись звука в клип идёт через mirv_streams и не зависит от mute), фокус возвращается
//! пользователю. Watcher работает в фоне весь джоб, переживает перезапуски CS2 между
//! проходами (игроки / 2 POV) и несколько окон.

use std::collections::HashSet;
use std::ffi::c_void;
use std::fs::OpenOptions;
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use windows::core::Interface;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::Media::Audio::{eConsole, eRender, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED};
use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};

type HWnd = *mut c_void;

const SW_HIDE: i32 = 0;
const SWP_NOSIZE: u32 = 0x0001;
const SWP_NOZORDER: u32 = 0x0004;
const SWP_NOACTIVATE: u32 = 0x0010;
const OFFSCREEN_X: i32 = -12000;
const OFFSCREEN_Y: i32 = -12000;

#[link(name = "user32")]
extern "system" {
    fn EnumWindows(lpEnumFunc: Option<unsafe extern "system" fn(HWnd, isize) -> i32>, lParam: isize) -> i32;
    fn GetWindowThreadProcessId(hWnd: HWnd, lpdwProcessId: *mut u32) -> u32;
    fn IsWindowVisible(hWnd: HWnd) -> i32;
    fn IsWindow(hWnd: HWnd) -> i32;
    fn SetWindowPos(hWnd: HWnd, hWndInsertAfter: HWnd, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
    fn ShowWindow(hWnd: HWnd, nCmdShow: i32) -> i32;
    fn GetForegroundWindow() -> HWnd;
    fn SetForegroundWindow(hWnd: HWnd) -> i32;
}

pub struct SilentGuard {
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}

impl SilentGuard {
    /// Запустить фоновый watcher тихой записи. Держать guard живым до конца джобы.
    pub fn start() -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let stop_thr = stop.clone();
        let debug = std::env::var("HLTC_SILENT_DEBUG").ok().filter(|v| !v.is_empty());
        let join = thread::Builder::new()
            .name("hltc-silent".into())
            .spawn(move || unsafe { run(stop_thr, debug) })
            .ok();
        Self { stop, join }
    }

    /// Остановить watcher (вызывается автоматически при Drop).
    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

impl Drop for SilentGuard {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

fn debug_log(path: &Option<String>, line: &str) {
    if let Some(p) = path {
        if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(p) {
            let _ = writeln!(f, "{}", line);
        }
    }
}

struct WinCtx {
    pids: HashSet<u32>,
    prev_fg: HWnd,
    hidden: Vec<(isize, u32)>,
}

unsafe extern "system" fn enum_proc(hwnd: HWnd, lparam: isize) -> i32 {
    let ctx = &mut *(lparam as *mut WinCtx);
    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, &mut pid);
    if ctx.pids.contains(&pid) {
        // Сначала уводим далеко за пределы всех мониторов: даже если CS2 успеет показать окно
        // до Hide, мигания на экране не будет. Затем прячем — пропадает кнопка с панели задач и Alt-Tab.
        SetWindowPos(hwnd, std::ptr::null_mut(), OFFSCREEN_X, OFFSCREEN_Y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        if IsWindowVisible(hwnd) != 0 {
            ShowWindow(hwnd, SW_HIDE);
        }
        if !ctx.hidden.iter().any(|(h, _)| *h == hwnd as isize) {
            ctx.hidden.push((hwnd as isize, pid));
        }
    }
    // если фокус всё-таки уехал в CS2 — возвращаем туда, где он был до старта записи
    let fg = GetForegroundWindow();
    if !fg.is_null() {
        let mut fpid = 0u32;
        GetWindowThreadProcessId(fg, &mut fpid);
        if ctx.pids.contains(&fpid) && !ctx.prev_fg.is_null() && ctx.prev_fg != fg && IsWindow(ctx.prev_fg) != 0 {
            SetForegroundWindow(ctx.prev_fg);
        }
    }
    1
}

unsafe fn cs2_pids() -> HashSet<u32> {
    let mut out = HashSet::new();
    let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
    let mut pe = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
    if Process32FirstW(snap, &mut pe).is_ok() {
        loop {
            let len = pe.szExeFile.iter().position(|&c| c == 0).unwrap_or(pe.szExeFile.len());
            let name = String::from_utf16_lossy(&pe.szExeFile[..len]);
            if name.eq_ignore_ascii_case("cs2.exe") {
                out.insert(pe.th32ProcessID);
            }
            if Process32NextW(snap, &mut pe).is_err() {
                break;
            }
        }
    }
    let _ = CloseHandle(snap);
    out
}

/// Приглушить все аудиосессии процессов CS2 на устройстве вывода по умолчанию.
/// Возвращает число сессий, которые удалось замьютить в этом проходе.
unsafe fn mute_cs2_sessions(pids: &HashSet<u32>) -> usize {
    let mut muted = 0usize;
    let Ok(enumerator) = CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL) else { return 0 };
    let Ok(device) = enumerator.GetDefaultAudioEndpoint(eRender, eConsole) else { return 0 };
    let Ok(mgr) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else { return 0 };
    let Ok(list) = mgr.GetSessionEnumerator() else { return 0 };
    let Ok(count) = list.GetCount() else { return 0 };
    for i in 0..count {
        let Ok(ctrl) = list.GetSession(i) else { continue };
        let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() else { continue };
        let Ok(pid) = ctrl2.GetProcessId() else { continue };
        if pids.contains(&pid) {
            if let Ok(vol) = ctrl.cast::<ISimpleAudioVolume>() {
                if vol.SetMute(true.into(), std::ptr::null()).is_ok() {
                    muted += 1;
                }
            }
        }
    }
    muted
}

unsafe fn run(stop: Arc<AtomicBool>, debug: Option<String>) {
    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    let prev_fg = GetForegroundWindow();
    debug_log(&debug, &format!("start prev_fg={:?} debug={:?}", prev_fg, debug));
    let mut seen_pids: HashSet<u32> = HashSet::new();
    let mut logged_hwnds: HashSet<isize> = HashSet::new();
    let mut last_muted = usize::MAX;
    let mut tick: u64 = 0;
    while !stop.load(Ordering::Relaxed) {
        let pids = cs2_pids();
        if !pids.is_empty() {
            if pids != seen_pids {
                if debug.is_some() {
                    let mut v: Vec<u32> = pids.iter().copied().collect();
                    v.sort();
                    debug_log(&debug, &format!("cs2 pids={:?}", v));
                }
                seen_pids = pids.clone();
            }
            let mut ctx = WinCtx { pids: pids.clone(), prev_fg, hidden: Vec::new() };
            EnumWindows(Some(enum_proc), &mut ctx as *mut WinCtx as isize);
            for (h, pid) in &ctx.hidden {
                if logged_hwnds.insert(*h) {
                    debug_log(&debug, &format!("hidden hwnd={:#x} pid={}", h, pid));
                }
            }
            // глушим звук чуть реже, чем двигаем окно (каждые ~60 мс)
            if tick % 4 == 0 {
                let muted = mute_cs2_sessions(&pids);
                if muted != last_muted {
                    debug_log(&debug, &format!("mute sessions={} pids={:?}", muted, pids.iter().copied().collect::<Vec<_>>()));
                    last_muted = muted;
                }
            }
        } else {
            last_muted = usize::MAX;
        }
        tick = tick.wrapping_add(1);
        thread::sleep(Duration::from_millis(15));
    }
    debug_log(&debug, "stop");
    CoUninitialize();
}
