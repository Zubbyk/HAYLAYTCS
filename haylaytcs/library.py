"""Библиотека нарезок: E:\\Highlights\\library.json + папки матчей."""

from __future__ import annotations

import json
import pathlib
import shutil

from .demo import OUT


def _lib_path(out_root: pathlib.Path | None = None) -> pathlib.Path:
    return (out_root or OUT) / "library.json"


def load_library(out_root: pathlib.Path | None = None) -> dict:
    root = out_root or OUT
    f = _lib_path(root)
    if not f.exists():
        return {"matches": {}}
    try:
        data = json.loads(f.read_text(encoding="utf-8"))
        if not isinstance(data, dict) or "matches" not in data:
            return {"matches": {}}
        # чистим записи, чьих папок больше нет
        alive = {k: v for k, v in data["matches"].items() if (root / k).exists()}
        data["matches"] = alive
        return data
    except Exception:
        return {"matches": {}}


def save_library(lib: dict, out_root: pathlib.Path | None = None) -> None:
    root = out_root or OUT
    root.mkdir(parents=True, exist_ok=True)
    _lib_path(root).write_text(json.dumps(lib, ensure_ascii=False, indent=1), encoding="utf-8")


def upsert_match(slug: str, entry: dict, out_root: pathlib.Path | None = None) -> dict:
    lib = load_library(out_root)
    lib["matches"][slug] = entry
    save_library(lib, out_root)
    return lib


def delete_match(slug: str, out_root: pathlib.Path | None = None) -> bool:
    root = (out_root or OUT).resolve()
    target = (root / slug).resolve()
    if root not in target.parents or not target.exists():
        return False
    shutil.rmtree(target, ignore_errors=True)
    lib = load_library(out_root)
    lib["matches"].pop(slug, None)
    save_library(lib, out_root)
    return True
