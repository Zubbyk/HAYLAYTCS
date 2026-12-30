"""Локальная веб-панель HAYLAYTCS: upload → анализ → настройки → нарезка → библиотека."""

from __future__ import annotations

import json
import mimetypes
import os
import pathlib
import re
import secrets
import threading
import time
import urllib.parse
import urllib.request
import webbrowser
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

from . import __version__
from .analyze import analyze_demo, filter_highlights
from .demo import ANALYSIS_CACHE, DEMO_CACHE, INCOMING, OUT, ROOT, WORK, cleanup_work_caches, prepare_demo
from .library import delete_match, load_library
from .pipeline import CATEGORIES, DEFAULT_CATEGORIES, run_cut_job
from .record import QUALITY
from .report import demo_slug

STATIC_DIR = pathlib.Path(__file__).resolve().parent / "static"
ME_PROFILE = {"name": "antkvasens", "steamid": "76561199102689363"}
DEFAULT_PORT = 8796


def _bandwidth(n: int) -> str:
    return f"{n}"


class AppState:
    def __init__(self):
        self.uploads: dict[str, dict] = {}
        self.job: dict | None = None
        self.job_lock = threading.Lock()
        self.run_lock = threading.Lock()  # один активный job
        self.server: ThreadingHTTPServer | None = None
        self.started_at = time.time()


STATE = AppState()


def _new_job(upload: dict, players: list[str], categories: list[str], quality: str) -> dict:
    meta = upload["analysis"]["meta"]
    selected = filter_highlights(upload["analysis"], players, categories)
    names = {p["steamid"]: p["name"] for p in meta.get("players", [])}
    return {
        "id": secrets.token_hex(6),
        "state": "running",
        "frac": 0.0,
        "stage": "prepare",
        "message": "Готовлю нарезку…",
        "log": [],
        "started": time.time(),
        "finished": None,
        "players": [names.get(s, s) for s in players],
        "categories": categories,
        "quality": quality,
        "quality_label": QUALITY.get(quality, QUALITY["hevc26"])["label"],
        "total_clips": len(selected),
        "done_clips": [],
        "results": [],
        "slug": upload.get("slug"),
        "error": None,
    }


def _run_job_thread(job: dict, upload: dict, players: list[str], categories: list[str], quality: str):
    lock = STATE.job_lock

    def progress(frac: float, stage: str, msg: str):
        with lock:
            job["frac"] = max(job["frac"], min(1.0, float(frac)))
            job["stage"] = stage
            job["message"] = msg
            log = job["log"]
            if not log or log[-1]["msg"] != msg:
                log.append({"t": round(time.time() - job["started"], 1), "msg": msg})
                if len(log) > 120:
                    del log[: len(log) - 120]
            if msg.startswith("Готово: "):
                job["done_clips"].append(msg[len("Готово: "):])

    try:
        res = run_cut_job(
            upload["analysis"], players, categories, quality,
            demo_name=upload["name"], out_root=OUT, progress=progress, cleanup=True,
        )
        with lock:
            job["results"] = res["results"]
            job["slug"] = res["slug"]
            job["match"] = res["match"]
            job["frac"] = 1.0
            job["state"] = "done"
            job["finished"] = time.time()
            job["stage"] = "done"
            job["message"] = "Готово!"
        STATE.uploads.pop(upload["id"], None)
        try:
            upload["path"].unlink(missing_ok=True)
        except Exception:
            pass
    except Exception as e:  # noqa: BLE001
        with lock:
            job["state"] = "error"
            job["error"] = str(e)
            job["finished"] = time.time()
            job["stage"] = "error"
            job["message"] = "Ошибка: " + str(e)
            job["log"].append({"t": round(time.time() - job["started"], 1), "msg": "ОШИБКА: " + str(e)})


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    server_version = "HAYLAYTCS/" + __version__

    # ---------- helpers ----------
    def log_message(self, fmt, *args):  # тише в консоли
        if os.environ.get("HLTC_VERBOSE"):
            super().log_message(fmt, *args)

    def _send(self, code: int, body: bytes, ctype: str = "application/json; charset=utf-8", headers: dict | None = None):
        self.send_response(code)
        self.send_header("Content-Type", ctype)
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", "no-store")
        if headers:
            for k, v in headers.items():
                self.send_header(k, v)
        self.end_headers()
        try:
            self.wfile.write(body)
        except (BrokenPipeError, ConnectionAbortedError, ConnectionResetError):
            pass

    def _json(self, obj, code: int = 200):
        self._send(code, json.dumps(obj, ensure_ascii=False).encode("utf-8"))

    def _error(self, msg: str, code: int = 400):
        self._json({"ok": False, "error": msg}, code)

    def _read_body(self) -> bytes:
        try:
            n = int(self.headers.get("Content-Length") or 0)
        except ValueError:
            n = 0
        if n <= 0:
            return b""
        chunks = []
        left = n
        while left > 0:
            chunk = self.rfile.read(min(left, 1024 * 1024))
            if not chunk:
                break
            chunks.append(chunk)
            left -= len(chunk)
        return b"".join(chunks)

    def _read_json(self) -> dict:
        raw = self._read_body()
        if not raw:
            return {}
        try:
            return json.loads(raw.decode("utf-8"))
        except Exception:
            return {}

    def _serve_file(self, path: pathlib.Path, download: bool = False):
        if not path.exists() or not path.is_file():
            self._send(404, b"Not found", "text/plain; charset=utf-8")
            return
        size = path.stat().st_size
        ctype = mimetypes.guess_type(str(path))[0] or "application/octet-stream"
        if path.suffix.lower() == ".mp4":
            ctype = "video/mp4"
        elif path.suffix.lower() in (".html", ".htm"):
            ctype = "text/html; charset=utf-8"
        elif path.suffix.lower() == ".json":
            ctype = "application/json; charset=utf-8"
        elif path.suffix.lower() == ".js":
            ctype = "application/javascript; charset=utf-8"
        elif path.suffix.lower() == ".css":
            ctype = "text/css; charset=utf-8"
        elif path.suffix.lower() == ".svg":
            ctype = "image/svg+xml"
        rng = self.headers.get("Range")
        start, end = 0, size - 1
        status = 200
        if rng:
            m = re.match(r"bytes=(\d*)-(\d*)", rng.strip())
            if m:
                if m.group(1):
                    start = int(m.group(1))
                    end = int(m.group(2)) if m.group(2) else size - 1
                elif m.group(2):
                    start = max(0, size - int(m.group(2)))
                    end = size - 1
                end = min(end, size - 1)
                if start > end or start >= size:
                    self.send_response(416)
                    self.send_header("Content-Range", f"bytes */{size}")
                    self.send_header("Content-Length", "0")
                    self.end_headers()
                    return
                status = 206
        length = end - start + 1
        self.send_response(status)
        self.send_header("Content-Type", ctype)
        self.send_header("Accept-Ranges", "bytes")
        self.send_header("Content-Length", str(length))
        if status == 206:
            self.send_header("Content-Range", f"bytes {start}-{end}/{size}")
        if download:
            self.send_header("Content-Disposition", f'attachment; filename="{path.name}"')
        self.send_header("Cache-Control", "no-cache")
        self.end_headers()
        try:
            with open(path, "rb") as f:
                f.seek(start)
                left = length
                while left > 0:
                    chunk = f.read(min(256 * 1024, left))
                    if not chunk:
                        break
                    self.wfile.write(chunk)
                    left -= len(chunk)
        except (BrokenPipeError, ConnectionAbortedError, ConnectionResetError):
            pass

    def _safe_view_path(self, url_path: str) -> tuple[pathlib.Path | None, str]:
        # /view/<slug>/<rest>
        parts = urllib.parse.unquote(url_path).split("/")
        # ['', 'view', slug, ...]
        if len(parts) < 4 or parts[1] != "view":
            return None, ""
        slug = parts[2]
        rest = "/".join(parts[3:])
        if not re.fullmatch(r"[A-Za-z0-9_.-]+", slug) or slug in (".", ".."):
            return None, ""
        root = (OUT / slug).resolve()
        target = (root / rest).resolve() if rest else root / "index.html"
        if root != target and root not in target.parents:
            return None, ""
        return target, rest

    # ---------- GET ----------
    def do_GET(self):
        parsed = urllib.parse.urlparse(self.path)
        path = parsed.path
        qs = urllib.parse.parse_qs(parsed.query)
        try:
            if path == "/api/status":
                return self._api_status()
            if path == "/api/job":
                with STATE.job_lock:
                    job = json.loads(json.dumps(STATE.job, ensure_ascii=False)) if STATE.job else None
                return self._json({"ok": True, "job": job})
            if path == "/api/library":
                lib = load_library(OUT)
                matches = sorted(lib["matches"].values(), key=lambda m: m.get("added_at", ""), reverse=True)
                return self._json({"ok": True, "matches": matches, "out_dir": str(OUT)})
            if path.startswith("/view/"):
                target, _ = self._safe_view_path(path)
                if target is None:
                    return self._send(404, b"Not found", "text/plain")
                return self._serve_file(target)
            if path in ("/", "/index.html"):
                return self._serve_file(STATIC_DIR / "index.html")
            if path.startswith("/static/"):
                rel = path[len("/static/"):]
                target = (STATIC_DIR / rel).resolve()
                if STATIC_DIR.resolve() not in target.parents and target != STATIC_DIR.resolve():
                    return self._send(404, b"Not found", "text/plain")
                return self._serve_file(target)
            if path == "/favicon.ico":
                ico = STATIC_DIR / "favicon.ico"
                if ico.exists():
                    return self._serve_file(ico)
                return self._send(404, b"", "image/x-icon")
            return self._send(404, b"Not found", "text/plain; charset=utf-8")
        except Exception as e:  # noqa: BLE001
            try:
                self._error(f"Внутренняя ошибка: {e}", 500)
            except Exception:
                pass

    def _api_status(self):
        hlae = ROOT / "tools" / "hlae" / "HLAE.exe"
        ffmpeg = ROOT / "tools" / "hlae" / "ffmpeg" / "bin" / "ffmpeg.exe"
        from .record import find_cs2_exe
        try:
            cs2 = str(find_cs2_exe())
        except Exception:
            cs2 = None
        with STATE.job_lock:
            job_running = bool(STATE.job and STATE.job.get("state") == "running")
        return self._json({
            "ok": True,
            "version": __version__,
            "out_dir": str(OUT),
            "out_exists": OUT.exists(),
            "cs2": cs2,
            "hlae": hlae.exists() and ffmpeg.exists(),
            "me": ME_PROFILE,
            "categories": CATEGORIES,
            "default_categories": DEFAULT_CATEGORIES,
            "qualities": [{"key": k, "label": v["label"]} for k, v in QUALITY.items()],
            "default_quality": "hevc26",
            "job_running": job_running,
        })

    # ---------- POST ----------
    def do_POST(self):
        parsed = urllib.parse.urlparse(self.path)
        path = parsed.path
        qs = urllib.parse.parse_qs(parsed.query)
        try:
            if path == "/api/upload":
                return self._api_upload(qs)
            if path == "/api/analyze":
                return self._api_analyze(self._read_json())
            if path == "/api/start":
                return self._api_start(self._read_json())
            if path == "/api/library/delete":
                return self._api_delete(self._read_json())
            if path == "/api/open-folder":
                return self._api_open_folder(self._read_json())
            if path == "/api/shutdown":
                return self._api_shutdown()
            return self._error("Неизвестный запрос", 404)
        except Exception as e:  # noqa: BLE001
            try:
                self._error(f"Внутренняя ошибка: {e}", 500)
            except Exception:
                pass

    def _api_upload(self, qs):
        name = urllib.parse.unquote(self.headers.get("X-Filename") or (qs.get("name", [""])[0]))
        name = os.path.basename(name.replace("\\", "/")) or "demo.dem"
        name = re.sub(r"[^\w.\- ()\[\]]+", "_", name, flags=re.UNICODE)
        if not re.search(r"\.(dem|zst|gz|bz2)$", name, re.I):
            return self._error("Нужен файл демки: .dem, .dem.zst, .dem.gz или .dem.bz2")
        INCOMING.mkdir(parents=True, exist_ok=True)
        upload_id = secrets.token_hex(8)
        dst = INCOMING / f"{upload_id}_{name}"
        try:
            n = int(self.headers.get("Content-Length") or 0)
        except ValueError:
            n = 0
        if n <= 0:
            return self._error("Пустой файл")
        left = n
        with open(dst, "wb") as f:
            while left > 0:
                chunk = self.rfile.read(min(left, 1024 * 1024))
                if not chunk:
                    break
                f.write(chunk)
                left -= len(chunk)
        if left > 0 or dst.stat().st_size != n:
            dst.unlink(missing_ok=True)
            return self._error("Файл загрузился не полностью, попробуй ещё раз")
        STATE.uploads[upload_id] = {"id": upload_id, "path": dst, "name": name, "size": n, "created": time.time()}
        return self._json({"ok": True, "upload_id": upload_id, "name": name, "size": n, "size_mb": round(n / 1048576, 1)})

    def _api_analyze(self, data):
        upload_id = data.get("upload_id", "")
        up = STATE.uploads.get(upload_id)
        if not up:
            return self._error("Загрузка не найдена — закинь демку ещё раз", 404)
        try:
            demo_path = prepare_demo(up["path"])
        except Exception as e:  # noqa: BLE001
            return self._error(f"Не удалось открыть демку: {e}")
        try:
            # свежий анализ (демка могла быть другой) — кэш по fingerprint
            from .demo import load_cache, save_cache
            t0 = time.time()
            cached = load_cache(demo_path)
            if cached is not None and "rules" in cached.get("meta", {}) and cached.get("meta", {}).get("demo") == str(demo_path):
                analysis = cached
            else:
                analysis = analyze_demo(str(demo_path))
                save_cache(demo_path, analysis)
            up["analysis"] = analysis
            up["demo_path"] = demo_path
            up["slug"] = demo_slug(analysis["meta"], str(demo_path))
            meta = dict(analysis["meta"])
            meta["parse_seconds"] = round(time.time() - t0, 1)
            return self._json({
                "ok": True,
                "upload_id": upload_id,
                "name": up["name"],
                "meta": meta,
                "highlights": analysis["highlights"],
                "slug": up["slug"],
                "me": ME_PROFILE,
            })
        except Exception as e:  # noqa: BLE001
            return self._error(f"Не получилось проанализировать демку: {e}", 500)

    def _api_start(self, data):
        upload_id = data.get("upload_id", "")
        up = STATE.uploads.get(upload_id)
        if not up or "analysis" not in up:
            return self._error("Сначала загрузи и проанализируй демку", 400)
        players = [str(x) for x in (data.get("players") or [])]
        valid_sids = {p["steamid"] for p in up["analysis"]["meta"].get("players", [])}
        players = [p for p in players if p in valid_sids]
        cats_valid = {c["key"] for c in CATEGORIES}
        categories = [c for c in (data.get("categories") or []) if c in cats_valid]
        quality = data.get("quality") or "hevc26"
        if quality not in QUALITY:
            quality = "hevc26"
        if not players:
            return self._error("Выбери хотя бы одного игрока", 400)
        if not categories:
            return self._error("Выбери хотя бы один тип моментов", 400)
        selected = filter_highlights(up["analysis"], players, categories)
        if not selected:
            return self._error("Под выбранные настройки ничего не нашлось — включи другие типы моментов или игроков", 400)
        if not STATE.run_lock.acquire(blocking=False):
            return self._error("Уже идёт нарезка — дождись окончания", 409)
        job = _new_job(up, players, categories, quality)
        with STATE.job_lock:
            STATE.job = job
        t = threading.Thread(target=self._job_wrapper, args=(job, up, players, categories, quality), daemon=True)
        t.start()
        return self._json({"ok": True, "job_id": job["id"], "total_clips": job["total_clips"]})

    def _job_wrapper(self, job, up, players, categories, quality):
        try:
            _run_job_thread(job, up, players, categories, quality)
        finally:
            try:
                STATE.run_lock.release()
            except RuntimeError:
                pass

    def _api_delete(self, data):
        slug = str(data.get("slug") or "")
        if not slug or not re.fullmatch(r"[A-Za-z0-9_.-]+", slug):
            return self._error("Некорректная папка", 400)
        with STATE.job_lock:
            if STATE.job and STATE.job.get("state") == "running":
                return self._error("Идёт нарезка — удалять матчи пока нельзя", 409)
        ok = delete_match(slug, OUT)
        return self._json({"ok": bool(ok), "error": None if ok else "Матч не найден"})

    def _api_open_folder(self, data):
        slug = str(data.get("slug") or "")
        target = OUT
        if slug:
            if not re.fullmatch(r"[A-Za-z0-9_.-]+", slug):
                return self._error("Некорректная папка", 400)
            cand = OUT / slug
            if cand.exists():
                target = cand
        OUT.mkdir(parents=True, exist_ok=True)
        try:
            os.startfile(str(target))  # type: ignore[attr-defined]
        except Exception as e:  # noqa: BLE001
            return self._error(f"Не получилось открыть проводник: {e}", 500)
        return self._json({"ok": True, "path": str(target)})

    def _api_shutdown(self):
        with STATE.job_lock:
            if STATE.job and STATE.job.get("state") == "running":
                return self._error("Идёт нарезка — дождись окончания", 409)
        self._json({"ok": True})
        srv = STATE.server
        if srv is not None:
            threading.Thread(target=lambda: (time.sleep(0.3), srv.shutdown()), daemon=True).start()


def _port_in_use(port: int) -> bool:
    try:
        with urllib.request.urlopen(f"http://127.0.0.1:{port}/api/status", timeout=1.5) as r:
            data = json.loads(r.read().decode("utf-8"))
            return bool(data.get("ok")) and "version" in data
    except Exception:
        return False


def serve(port: int = DEFAULT_PORT, open_browser: bool = True):
    """Запустить локальную панель. Если уже запущена — просто открывает браузер."""
    url = f"http://127.0.0.1:{port}/"
    if _port_in_use(port):
        print(f"HAYLAYTCS уже запущен: {url}")
        if open_browser:
            webbrowser.open(url)
        return 0
    try:
        server = ThreadingHTTPServer(("127.0.0.1", port), Handler)
    except OSError as e:
        print(f"Не удалось занять порт {port}: {e}")
        return 1
    server.daemon_threads = True
    STATE.server = server
    OUT.mkdir(parents=True, exist_ok=True)
    print(f"HAYLAYTCS {__version__} — панель: {url}")
    print(f"Клипы сохраняются в: {OUT}")
    print("Закрыть приложение можно кнопкой «Выход» в панели (или Ctrl+C в этом окне).")
    if open_browser:
        threading.Timer(0.5, lambda: webbrowser.open(url)).start()
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        try:
            server.server_close()
        except Exception:
            pass
    return 0
