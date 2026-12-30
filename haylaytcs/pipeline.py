"""Пайплайн нарезки: анализ → запись → кодирование → отчёт → библиотека → уборка."""

from __future__ import annotations

import datetime as _dt
import json
import pathlib

from .analyze import filter_highlights
from .demo import OUT, cleanup_work_caches, load_cache, save_cache
from .library import upsert_match
from .record import QUALITY, record_highlights
from .report import build_report, demo_slug

# Категории моментов для интерфейса (порядок = порядок в панели)
CATEGORIES = [
    {"key": "multi", "label": "2K и выше", "hint": "2K, 3K, 4K, ACE в одном раунде"},
    {"key": "clutch", "label": "Клатчи 1vN", "hint": "1v1 и сложнее: остался последним и выиграл раунд"},
    {"key": "defuse", "label": "Дефьюзы", "hint": "Обезвреживание бомбы"},
    {"key": "winning", "label": "Победные килы", "hint": "Последний кил раунда при победе по убийствам"},
    {"key": "opening", "label": "Первые килы раунда", "hint": "Opening kill — первый кил раунда"},
    {"key": "awp", "label": "AWP: ноускоуп / в прыжке", "hint": "Одиночные AWP-килы только такие; AWP в 2K+ попадает как часть мультикила"},
    {"key": "funny", "label": "Смешные смерти", "hint": "Суицид, граната/молотов, тиммкил, через дым, ослеплённый, в прыжке (POV жертвы)"},
    {"key": "knife", "label": "Ножевые килы", "hint": "Ножевые килы в обычных раундах; ножевой раунд в начале матча не режется"},
]
DEFAULT_CATEGORIES = ["multi", "clutch", "defuse", "winning", "opening", "awp", "funny", "knife"]


def read_manifest(out_dir: pathlib.Path) -> dict:
    mpath = out_dir / "clips" / "manifest.json"
    if not mpath.exists():
        return {}
    try:
        raw = json.loads(mpath.read_text(encoding="utf-8"))
    except Exception:
        return {}
    out = {}
    for hid, rec in raw.items():
        if rec.get("file") and (out_dir / "clips" / rec["file"]).exists():
            out[hid] = rec
    return out


def _match_entry(slug: str, out_dir: pathlib.Path, analysis: dict, players: list[str], demo_name: str) -> dict:
    meta = analysis["meta"]
    manifest = read_manifest(out_dir)
    clips = [dict(v, id=k) for k, v in manifest.items()]
    clips.sort(key=lambda c: (c.get("rank") or 999, c.get("player") or ""))
    total_mb = round(sum((out_dir / "clips" / c["file"]).stat().st_size for c in clips if (out_dir / "clips" / c["file"]).exists()) / (1024 * 1024), 1)
    # игроки = все, чьи POV есть в папке клипов (плюс выбранные в этом запуске)
    clip_players = {c.get("player") for c in clips}
    players_out = [
        {"steamid": p["steamid"], "name": p["name"]}
        for p in meta.get("players", [])
        if p["steamid"] in set(players) or p["name"] in clip_players
    ]
    return {
        "slug": slug,
        "map": meta.get("map", "?"),
        "server": meta.get("server", ""),
        "rounds": meta.get("rounds", 0),
        "score": meta.get("score", {}),
        "demo_name": demo_name,
        "added_at": _dt.datetime.now().isoformat(timespec="seconds"),
        "players": players_out,
        "clips": clips,
        "clips_count": len(clips),
        "total_mb": total_mb,
        "highlights_total": len(analysis.get("highlights", [])),
    }


def run_cut_job(
    analysis: dict,
    players: list[str],
    categories: list[str],
    quality: str = "hevc26",
    *,
    demo_name: str = "",
    out_root: pathlib.Path | None = None,
    progress=None,
    cleanup: bool = True,
) -> dict:
    """Полный цикл нарезки. progress(frac 0..1, stage, message)."""
    root = out_root or OUT
    pf = progress or (lambda *a, **k: None)
    selected = filter_highlights(analysis, players, categories)
    if not selected:
        raise ValueError("Нет моментов под выбранных игроков и категории")
    changed = [h for h in selected if h["steamid"] in set(players)]
    demo_path = pathlib.Path(analysis["meta"]["demo"])
    slug = demo_slug(analysis["meta"], str(demo_path))
    out_dir = root / slug
    out_dir.mkdir(parents=True, exist_ok=True)
    if quality not in QUALITY:
        quality = "hevc26"

    pf(0.02, "prepare", f"Готовлю нарезку: {len(selected)} клип(ов), качество — {QUALITY[quality]['label']}")
    results = record_highlights(
        analysis, selected, out_dir, width=1920, height=1080, fps=60, quality=quality,
        progress=lambda frac, stage, msg: pf(0.03 + 0.90 * frac, stage, msg),
    )

    pf(0.94, "report", "Собираю отчёт и обновляю библиотеку…")
    manifest = read_manifest(out_dir)
    clips_for_report = {k: {"file": "clips/" + v["file"], **v} for k, v in manifest.items()}
    my_name = None
    if len(players) == 1:
        for p in analysis["meta"].get("players", []):
            if p["steamid"] == players[0]:
                my_name = p["name"]
    build_report(analysis, my_player=None, out_root=root, clips=clips_for_report)

    entry = _match_entry(slug, out_dir, analysis, players, demo_name or demo_path.name)
    upsert_match(slug, entry, root)

    if cleanup:
        cleanup_work_caches(remove_incoming=True)

    pf(1.0, "done", "Готово")
    return {"slug": slug, "out_dir": str(out_dir), "results": results, "match": entry}


def get_or_analyze(demo_path: str | pathlib.Path) -> dict:
    """Кэшированный анализ демки (для CLI/повторного использования)."""
    from .analyze import analyze_demo
    from .demo import prepare_demo

    p = prepare_demo(str(demo_path))
    data = load_cache(p)
    if data is None or "rules" not in data.get("meta", {}):
        data = analyze_demo(str(p))
        save_cache(p, data)
    return data
