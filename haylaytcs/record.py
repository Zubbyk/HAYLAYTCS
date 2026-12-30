"""Запись клипов v2: сегменты с jump-cut'ами, финальный HEVC-рендер, прогресс."""

from __future__ import annotations

import json
import os
import pathlib
import re
import shutil
import subprocess
import time
import uuid

from .demo import ROOT

DEFAULT_CS2 = r"E:\SteamLibrary\steamapps\common\Counter-Strike Global Offensive\game\bin\win64\cs2.exe"
CS2_CANDIDATES = [
    DEFAULT_CS2,
    r"C:\Program Files (x86)\Steam\steamapps\common\Counter-Strike Global Offensive\game\bin\win64\cs2.exe",
    r"D:\SteamLibrary\steamapps\common\Counter-Strike Global Offensive\game\bin\win64\cs2.exe",
]

QUALITY = {
    "hevc26": {
        "label": "HEVC 1080p60 CRF 26 (компактно)",
        "video": ["-c:v", "libx265", "-preset", "fast", "-crf", "26", "-tag:v", "hvc1", "-x265-params", "log-level=error"],
    },
    "hevc22": {
        "label": "HEVC 1080p60 CRF 22 (максимум качества)",
        "video": ["-c:v", "libx265", "-preset", "fast", "-crf", "22", "-tag:v", "hvc1", "-x265-params", "log-level=error"],
    },
    "h264": {
        "label": "H.264 1080p60 CRF 23 (совместимость)",
        "video": ["-c:v", "libx264", "-preset", "slow", "-crf", "23"],
    },
}
AUDIO_ARGS = ["-c:a", "aac", "-b:a", "128k"]


def find_cs2_exe() -> pathlib.Path:
    env = os.environ.get("CS2_EXE")
    if env and pathlib.Path(env).exists():
        return pathlib.Path(env)
    for c in CS2_CANDIDATES:
        if pathlib.Path(c).exists():
            return pathlib.Path(c)
    raise FileNotFoundError("cs2.exe не найден. Укажи переменной окружения CS2_EXE путь к cs2.exe")


def _tasklist(name: str) -> set[int]:
    try:
        out = subprocess.run(
            ["tasklist", "/FI", f"IMAGENAME eq {name}", "/FO", "CSV", "/NH"],
            capture_output=True, text=True, timeout=15,
        ).stdout
    except Exception:
        return set()
    pids = set()
    for line in out.splitlines():
        m = re.match(r'"([^"]+)","(\d+)"', line.strip())
        if m and m.group(1).lower() == name.lower():
            pids.add(int(m.group(2)))
    return pids


def _run(cmd: list[str], timeout: float | None = None) -> subprocess.CompletedProcess:
    return subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=timeout)


def _ffprobe_duration(ffprobe: pathlib.Path, path: pathlib.Path) -> float | None:
    try:
        r = _run([str(ffprobe), "-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", str(path)], timeout=30)
        return float(r.stdout.strip())
    except Exception:
        return None


def split_sessions(clips: list[dict]) -> list[list[dict]]:
    """Разложить хайлайты на сессии: внутри сессии окна идут строго вперёд без пересечений."""
    sessions: list[list[dict]] = []
    for h in sorted(clips, key=lambda x: x["start_tick"]):
        first_start = h["segments"][0][0]
        placed = False
        for s in sessions:
            last_end = s[-1]["segments"][-1][1]
            if first_start > last_end + 8:
                s.append(h)
                placed = True
                break
        if not placed:
            sessions.append([h])
    sessions.sort(key=lambda s: s[0]["start_tick"])
    return sessions


def flatten_tasks(session: list[dict]) -> list[dict]:
    tasks = []
    for h in session:
        for si, (s, e) in enumerate(h["segments"]):
            tasks.append({
                "hid": h["id"], "round": h["round"], "player": h["player"], "kind": h["kind"],
                "seg_idx": si, "seg_count": len(h["segments"]),
                "start": max(3, int(s)), "end": max(int(e), max(3, int(s)) + 64),
            })
    tasks.sort(key=lambda t: t["start"])
    return tasks


def build_cfg(tasks: list[dict], rec_dir: pathlib.Path, fps: int, crf: int) -> str:
    lines = [
        "mirv_streams record screen enabled 1",
        f"mirv_streams record fps {fps}",
        f'mirv_streams record name "{rec_dir}"',
        f'mirv_streams settings add ffmpeg hltc "-c:v libx264 -preset veryfast -crf {crf} -pix_fmt yuv420p -movflags +faststart {{QUOTE}}{{AFX_OUTPUT_FILE}}{{QUOTE}}"',
        'mirv_streams settings edit hltc path "{RECORD_PATH}\\{TAKE}{TAKE_NUMBER}.mp4"',
        "mirv_streams settings edit afxDefault settings hltc",
        "mirv_streams record startMovieWav 1",
        "mirv_cmd clear",
        # чистим кадр: телеметрия CS2 (FPS/мс) + строка TrueView от FACEIT
        "cl_hud_telemetry_frametime_show 0",
        "cl_hud_telemetry_ping_show 0",
        "cl_hud_telemetry_net_misdelivery_show 0",
        "cl_hud_telemetry_net_quality_graph_show 0",
        "cl_hud_telemetry_serverrecvmargin_graph_show 0",
        "cl_hud_telemetry_net_detailed 0",
        "cl_showfps 0",
    ]
    first = tasks[0]
    jump_to = max(0, first["start"] - 20)
    init = "demo_ui_mode 0; mirv_panorama panelstyle panelId=trueview_row opacity=0; demo_timescale 1"
    if jump_to > 10:
        init += f"; demo_gototick {jump_to}"
    lines.append(f'mirv_cmd addAtTick 2 "{init}"')
    for i, t in enumerate(tasks):
        if i == 0:
            lines.append(f'mirv_cmd addAtTick {t["start"]} "demo_timescale 1; mirv_streams record start"')
        else:
            lines.append(f'mirv_cmd addAtTick {t["start"]} "mirv_streams record start"')
        if i + 1 < len(tasks):
            nxt = tasks[i + 1]
            jump = max(t["end"] + 1, nxt["start"] - 20)
            lines.append(f'mirv_cmd addAtTick {t["end"]} "mirv_streams record end; demo_gototick {jump}"')
        else:
            lines.append(f'mirv_cmd addAtTick {t["end"]} "mirv_streams record end"')
            lines.append(f'mirv_cmd addAtTick {t["end"] + 25} "quit"')
    return "\n".join(lines) + "\n"


def encode_clip(
    ffmpeg: pathlib.Path, ffprobe: pathlib.Path, takes: list[tuple[pathlib.Path, pathlib.Path]],
    out_file: pathlib.Path, quality: str = "hevc26", width: int = 1920, height: int = 1080, fps: int = 60,
) -> tuple[bool, float | None, str]:
    """Склеить take'ы (видео+audio.wav) в один финальный клип с жёсткими склейками."""
    q = QUALITY.get(quality, QUALITY["hevc26"])
    out_file.parent.mkdir(parents=True, exist_ok=True)
    args = [str(ffmpeg), "-y", "-v", "error"]
    n = len(takes)
    has_audio = all(a.exists() for _, a in takes)
    for v, a in takes:
        args += ["-i", str(v)]
        if has_audio:
            args += ["-i", str(a)]
    if n == 1:
        args += ["-map", "0:v:0"]
        if has_audio:
            args += ["-map", "1:a:0"]
    elif has_audio:
        fc = "".join(f"[{2 * i}:v:0][{2 * i + 1}:a:0]" for i in range(n)) + f"concat=n={n}:v=1:a=1[v][a]"
        args += ["-filter_complex", fc, "-map", "[v]", "-map", "[a]"]
    else:
        fc = "".join(f"[{i}:v:0]" for i in range(n)) + f"concat=n={n}:v=1:a=0[v]"
        args += ["-filter_complex", fc, "-map", "[v]"]
    args += q["video"]
    if has_audio:
        args += AUDIO_ARGS
    args += ["-movflags", "+faststart", str(out_file)]
    try:
        r = _run(args, timeout=1800)
    except subprocess.TimeoutExpired:
        return False, None, "ffmpeg timeout"
    if r.returncode != 0 or not out_file.exists() or out_file.stat().st_size < 1000:
        return False, None, (r.stderr or "").strip()[:400]
    return True, _ffprobe_duration(ffprobe, out_file), ""


def record_session(
    demo_path: str,
    session: list[dict],
    steamid: str,
    rec_dir: pathlib.Path,
    *,
    width: int = 1920,
    height: int = 1080,
    fps: int = 60,
    crf: int = 18,
    timeout_extra: float = 100.0,
    on_take_start=None,
    on_take_finish=None,
    on_log=None,
) -> dict[int, tuple[pathlib.Path, pathlib.Path]]:
    """Запустить CS2+HLAE и записать все сегменты сессии. Возвращает {take_index: (video, wav)}."""
    hlae_dir = ROOT / "tools" / "hlae"
    hlae = hlae_dir / "HLAE.exe"
    hook = hlae_dir / "x64" / "AfxHookSource2.dll"
    ffmpeg = hlae_dir / "ffmpeg" / "bin" / "ffmpeg.exe"
    for f in (hlae, hook, ffmpeg):
        if not f.exists():
            raise FileNotFoundError(f"Не найден {f}. Скачай HLAE 2.194.0 в tools/hlae и ffmpeg в tools/hlae/ffmpeg/bin")
    cs2 = find_cs2_exe()
    if _tasklist("cs2.exe"):
        raise RuntimeError("CS2 уже запущен. Закрой игру (и FACEIT Anti-Cheat) перед нарезкой.")
    if _tasklist("FACEITClient.exe") or _tasklist("FACEITService.exe"):
        raise RuntimeError("FACEIT Anti-Cheat ещё работает. Закрой его перед нарезкой.")

    tasks = flatten_tasks(session)
    rec_dir.mkdir(parents=True, exist_ok=True)
    game_csgo = cs2.parents[2] / "csgo"
    cfg_name = f"hltc_{uuid.uuid4().hex[:6]}.cfg"
    cfg_path = game_csgo / "cfg" / cfg_name
    console_log = game_csgo / "console.log"
    cfg_path.write_text(build_cfg(tasks, rec_dir, fps, crf), encoding="utf-8")
    try:
        console_log.unlink(missing_ok=True)
    except Exception:
        pass

    cmdline = (
        f'-insecure -novid -condebug +mirv_pov x{steamid} +playdemo "{demo_path}" '
        f"+exec {cfg_name} -w {width} -h {height} -sw"
    )
    args = [
        str(hlae), "-noGui", "-autoStart", "-noConfig", "-afxDisableSteamStorage",
        "-customLoader", "-hookDllPath", str(hook), "-programPath", str(cs2), "-cmdLine", cmdline,
    ]

    expected = sum((t["end"] - t["start"]) / 64.0 for t in tasks)
    timeout = timeout_extra + expected + len(tasks) * 6.0
    proc = subprocess.Popen(args)
    try:
        rc = proc.wait(timeout=40)
    except subprocess.TimeoutExpired:
        rc = None
    if rc not in (0, None):
        raise RuntimeError(
            f"HLAE не смог запустить CS2 (код {rc}; 2002 = доступ запрещён). Закрой CS2 и FACEIT Anti-Cheat."
        )

    t0 = time.time()
    deadline = t0 + timeout
    our_pids: set[int] = set()
    started = False
    log_offset = 0
    cur_take = None
    finished = 0
    while time.time() < deadline:
        now_pids = _tasklist("cs2.exe")
        new_pids = now_pids - our_pids
        if new_pids:
            our_pids |= new_pids
            started = True
        # читаем новые строки console.log
        try:
            if console_log.exists():
                size = console_log.stat().st_size
                if size < log_offset:
                    log_offset = 0
                if size > log_offset:
                    with open(console_log, "r", encoding="utf-8", errors="replace") as f:
                        f.seek(log_offset)
                        chunk = f.read()
                        log_offset = f.tell()
                    for line in chunk.splitlines():
                        m = re.search(r'Recording to ".*?take(\d+)"', line)
                        if m:
                            cur_take = int(m.group(1))
                            if on_take_start:
                                on_take_start(cur_take, tasks[cur_take] if cur_take < len(tasks) else None)
                        elif "Starting recording" in line:
                            pass
                        elif "Finishing recording" in line:
                            if cur_take is not None and on_take_finish:
                                on_take_finish(cur_take, tasks[cur_take] if cur_take < len(tasks) else None)
                            finished += 1
                        elif on_log and ("AFXERROR" in line or "Unknown command" in line or "Error" in line and "mirv" in line.lower()):
                            on_log(line.strip())
        except Exception:
            pass
        if started and not (now_pids & our_pids):
            break
        time.sleep(0.5)
    else:
        for pid in our_pids:
            _run(["taskkill", "/PID", str(pid), "/F"])
        time.sleep(1.5)

    try:
        cfg_path.unlink(missing_ok=True)
    except Exception:
        pass

    takes = {}
    for i in range(len(tasks)):
        v = rec_dir / f"take{i:04d}.mp4"
        a = rec_dir / f"take{i:04d}" / "audio.wav"
        if v.exists() and v.stat().st_size > 10_000:
            takes[i] = (v, a)
    return takes


def record_highlights(
    analysis: dict,
    highlights: list[dict],
    out_dir: pathlib.Path,
    *,
    width: int = 1920,
    height: int = 1080,
    fps: int = 60,
    quality: str = "hevc26",
    progress=None,
    keep_takes: bool = False,
) -> list[dict]:
    """Записать выбранные хайлайты (POV каждого выбранного игрока) и закодировать в финальные клипы.

    progress(frac: float 0..1, stage: str, message: str) — колбэк прогресса.
    Возвращает список результатов по клипам.
    """
    if not highlights:
        return []
    pf = progress or (lambda *a, **k: None)
    demo_path = analysis["meta"]["demo"]
    out_clips = out_dir / "clips"
    out_clips.mkdir(parents=True, exist_ok=True)
    hlae_dir = ROOT / "tools" / "hlae"
    ffmpeg = hlae_dir / "ffmpeg" / "bin" / "ffmpeg.exe"
    ffprobe = hlae_dir / "ffmpeg" / "bin" / "ffprobe.exe"

    # порядок и ранги внутри выбранного набора
    ordered = sorted(highlights, key=lambda h: (-h["score"], h["start_tick"]))
    for i, h in enumerate(ordered, 1):
        h["_sel_rank"] = i

    rec_sec = {h["id"]: sum(e - s for s, e in h["segments"]) / 64.0 for h in ordered}
    enc_sec = {h["id"]: max(3.0, h["duration"] * 0.8) for h in ordered}
    total_weight = sum(rec_sec[h["id"]] + enc_sec[h["id"]] for h in ordered)
    done_weight = [0.0]

    def report_progress(msg, stage="record"):
        frac = min(0.995, done_weight[0] / total_weight) if total_weight else 0.0
        pf(frac, stage, msg)

    by_player: dict[str, list[dict]] = {}
    for h in ordered:
        by_player.setdefault(h["steamid"], []).append(h)

    results: list[dict] = []
    for sid, pl_clips in by_player.items():
        sessions = split_sessions(pl_clips)
        for session in sessions:
            rec_dir = out_dir / f"_takes_{uuid.uuid4().hex[:6]}"
            tasks = flatten_tasks(session)
            take_to_hl = {i: t for i, t in enumerate(tasks)}
            seg_done = {h["id"]: 0 for h in session}
            seg_total = {h["id"]: len(h["segments"]) for h in session}

            def on_take_start(take_idx, task):
                if task:
                    report_progress(
                        f"Пишу POV {task['player']} · {task['kind']} · раунд {task['round']}"
                        + (f" (часть {task['seg_idx'] + 1}/{task['seg_count']})" if task["seg_count"] > 1 else "")
                    )

            def on_take_finish(take_idx, task):
                if not task:
                    return
                hid = task["hid"]
                seg_done[hid] += 1
                done_weight[0] += rec_sec[hid] / seg_total[hid]
                report_progress(f"Записан сегмент: {task['player']} · {task['kind']} · раунд {task['round']}")

            takes = record_session(
                demo_path, session, sid, rec_dir,
                width=width, height=height, fps=fps,
                on_take_start=on_take_start, on_take_finish=on_take_finish,
            )

            # --- кодируем клипы сессии ---
            for h in session:
                report_progress(f"Кодирую клип {h['_sel_rank']} · {h['kind']} · {h['player']} · раунд {h['round']}", "encode")
                take_pairs = []
                ok = True
                # найти take-индексы, относящиеся к этому хайлайту (по порядку сегментов)
                t_indices = [i for i, t in take_to_hl.items() if t["hid"] == h["id"]]
                for ti in sorted(t_indices):
                    if ti in takes:
                        take_pairs.append(takes[ti])
                    else:
                        ok = False
                fname = f"{h['_sel_rank']:02d}_{h['id']}.mp4"
                out_file = out_clips / fname
                if ok and take_pairs:
                    ok, vdur, err = encode_clip(ffmpeg, ffprobe, take_pairs, out_file, quality=quality, width=width, height=height, fps=fps)
                else:
                    vdur, err = None, "нет take-файлов"
                status = "ok"
                expected = h["duration"]
                if not ok:
                    status = "error"
                    pf(min(0.995, done_weight[0] / total_weight), "error", f"Ошибка кодирования {fname}: {err}")
                elif vdur is not None and abs(vdur - expected) > 1.8:
                    status = "warn"
                if ok:
                    size_mb = round(out_file.stat().st_size / (1024 * 1024), 2)
                    results.append({
                        "id": h["id"], "rank": h["_sel_rank"], "player": h["player"], "round": h["round"],
                        "kind": h["kind"], "file": fname, "duration": round(vdur, 2) if vdur else None,
                        "expected_duration": expected, "size_mb": size_mb, "status": status,
                        "cut_seconds": h.get("cut_seconds", 0.0), "segments": len(h["segments"]),
                    })
                else:
                    results.append({
                        "id": h["id"], "rank": h["_sel_rank"], "player": h["player"], "round": h["round"],
                        "kind": h["kind"], "file": None, "status": "error", "error": err,
                    })
                done_weight[0] += enc_sec[h["id"]]
                report_progress(f"Готово: {h['kind']} · {h['player']} · раунд {h['round']}")

            if keep_takes:
                pass
            else:
                shutil.rmtree(rec_dir, ignore_errors=True)

    manifest_path = out_clips / "manifest.json"
    manifest = {}
    if manifest_path.exists():
        try:
            manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
        except Exception:
            manifest = {}
    for r in results:
        manifest[r["id"]] = r
    manifest_path.write_text(json.dumps(manifest, ensure_ascii=False, indent=1), encoding="utf-8")
    return results
