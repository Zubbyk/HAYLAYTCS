"""Работа с файлами демок: распаковка .zst/.gz/.bz2 и кэш в work/."""

from __future__ import annotations

import bz2
import gzip
import hashlib
import json
import os
import pathlib
import shutil

ROOT = pathlib.Path(__file__).resolve().parent.parent
WORK = ROOT / "work"
DEMO_CACHE = WORK / "demos"
INCOMING = WORK / "incoming"
ANALYSIS_CACHE = WORK / "analysis"
OUT = pathlib.Path(os.environ.get("HLTC_OUT", r"E:\Highlights"))

COMPRESSED_EXT = (".zst", ".gz", ".bz2", ".dem.zst", ".dem.gz", ".dem.bz2")


def _decompress_zstd(src: pathlib.Path, dst: pathlib.Path) -> None:
    import zstandard as zstd

    dctx = zstd.ZstdDecompressor()
    with open(src, "rb") as fi, open(dst, "wb") as fo:
        dctx.copy_stream(fi, fo)


def _decompress_gzip(src: pathlib.Path, dst: pathlib.Path) -> None:
    with gzip.open(src, "rb") as fi, open(dst, "wb") as fo:
        shutil.copyfileobj(fi, fo, length=1024 * 1024)


def _decompress_bz2(src: pathlib.Path, dst: pathlib.Path) -> None:
    with bz2.open(src, "rb") as fi, open(dst, "wb") as fo:
        shutil.copyfileobj(fi, fo, length=1024 * 1024)


def _sniff_compression(src: pathlib.Path) -> str | None:
    with open(src, "rb") as f:
        head = f.read(8)
    if head[:4] == b"\x28\xb5\x2f\xfd":
        return "zst"
    if head[:2] == b"\x1f\x8b":
        return "gz"
    if head[:3] == b"BZh":
        return "bz2"
    if head[:7] == b"PBDEMS2":
        return "dem"
    return None


def prepare_demo(path: str | pathlib.Path) -> pathlib.Path:
    """Вернуть путь к распакованному .dem. Сжатые файлы кэшируются в work/demos."""
    src = pathlib.Path(path).expanduser().resolve()
    if not src.exists():
        raise FileNotFoundError(f"Демка не найдена: {src}")

    low = src.name.lower()
    if low.endswith(".dem"):
        # уже .dem — проверяем, что это действительно demo, а не мусор с расширением
        if _sniff_compression(src) != "dem":
            raise ValueError(f"Файл не похож на CS2 демку (нет сигнатуры PBDEMS2): {src}")
        return src

    kind = None
    if low.endswith(".zst"):
        kind = "zst"
    elif low.endswith(".gz"):
        kind = "gz"
    elif low.endswith(".bz2"):
        kind = "bz2"
    else:
        kind = _sniff_compression(src)
        if kind == "dem":
            return src
        if kind is None:
            raise ValueError(
                f"Не понимаю формат файла: {src.name}. Нужен .dem, .dem.zst, .dem.gz или .dem.bz2"
            )

    raw_name = src.name
    for ext in (".zst", ".gz", ".bz2"):
        if raw_name.lower().endswith(ext):
            raw_name = raw_name[: -len(ext)]
            break
    if not raw_name.lower().endswith(".dem"):
        raw_name += ".dem"

    DEMO_CACHE.mkdir(parents=True, exist_ok=True)
    cached = DEMO_CACHE / raw_name
    if cached.exists() and cached.stat().st_size > 0 and _sniff_compression(cached) == "dem":
        return cached

    tmp = cached.with_suffix(cached.suffix + ".part")
    if kind == "zst":
        _decompress_zstd(src, tmp)
    elif kind == "gz":
        _decompress_gzip(src, tmp)
    else:
        _decompress_bz2(src, tmp)
    if _sniff_compression(tmp) != "dem":
        tmp.unlink(missing_ok=True)
        raise ValueError(f"После распаковки это не CS2 демка: {src}")
    tmp.replace(cached)
    return cached


def demo_fingerprint(demo_path: pathlib.Path) -> str:
    st = demo_path.stat()
    key = f"{demo_path.resolve()}|{st.st_size}|{int(st.st_mtime)}"
    return hashlib.sha1(key.encode("utf-8")).hexdigest()[:16]


def load_cache(demo_path: pathlib.Path) -> dict | None:
    fp = demo_fingerprint(demo_path)
    f = ANALYSIS_CACHE / f"{fp}.json"
    if f.exists():
        try:
            return json.loads(f.read_text(encoding="utf-8"))
        except Exception:
            return None
    return None


def save_cache(demo_path: pathlib.Path, data: dict) -> pathlib.Path:
    fp = demo_fingerprint(demo_path)
    ANALYSIS_CACHE.mkdir(parents=True, exist_ok=True)
    f = ANALYSIS_CACHE / f"{fp}.json"
    f.write_text(json.dumps(data, ensure_ascii=False, indent=1), encoding="utf-8")
    return f


def cleanup_demo_cache(demo_path: pathlib.Path | None = None) -> None:
    """Удалить распакованную демку и кэш анализа (после нарезки), чтобы не занимать место."""
    try:
        if demo_path is not None and demo_path.exists() and DEMO_CACHE in demo_path.resolve().parents:
            demo_path.unlink(missing_ok=True)
    except Exception:
        pass
    try:
        fp = demo_fingerprint(demo_path) if demo_path is not None and demo_path.exists() else None
        if fp:
            (ANALYSIS_CACHE / f"{fp}.json").unlink(missing_ok=True)
    except Exception:
        pass


def cleanup_work_caches(remove_incoming: bool = False) -> None:
    """Подчистить work/ (демки, кэш анализа, входящие файлы) — вызывается после успешной нарезки."""
    for d in (DEMO_CACHE, ANALYSIS_CACHE):
        try:
            if d.exists():
                for f in d.iterdir():
                    if f.is_file():
                        f.unlink(missing_ok=True)
                    elif f.is_dir():
                        shutil.rmtree(f, ignore_errors=True)
        except Exception:
            pass
    if remove_incoming:
        try:
            if INCOMING.exists():
                for f in INCOMING.iterdir():
                    if f.is_file():
                        f.unlink(missing_ok=True)
        except Exception:
            pass
