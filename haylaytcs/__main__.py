"""CLI HAYLAYTCS: web (локальная панель, по умолчанию), scan (отчёт), cut (полная нарезка)."""

from __future__ import annotations

import argparse
import sys
import time
import webbrowser

from . import __version__
from .analyze import filter_highlights
from .demo import OUT
from .pipeline import CATEGORIES, DEFAULT_CATEGORIES, get_or_analyze, read_manifest, run_cut_job
from .record import QUALITY
from .report import build_report, demo_slug
from .tagru import KIND_RU, tag_ru


def _fix_stdout():
    try:
        sys.stdout.reconfigure(encoding="utf-8", errors="replace")
        sys.stderr.reconfigure(encoding="utf-8", errors="replace")
    except Exception:
        pass


def resolve_player(meta: dict, q: str) -> dict:
    ql = (q or "").strip().lower()
    players = meta.get("players", [])
    for pl in players:
        if pl["name"].lower() == ql or pl["steamid"] == ql:
            return pl
    part = [pl for pl in players if ql and ql in pl["name"].lower()]
    if len(part) == 1:
        return part[0]
    names = ", ".join(f"{pl['name']} ({pl['steamid']})" for pl in players)
    if part:
        raise SystemExit(f"Неоднозначный ник '{q}'. Подходят: {', '.join(p['name'] for p in part)}")
    raise SystemExit(f"Игрок '{q}' не найден. В демке: {names}")


def cmd_web(args):
    from .web import serve

    rc = serve(port=args.port, open_browser=not args.no_browser)
    raise SystemExit(rc)


def cmd_scan(args):
    data = get_or_analyze(args.demo)
    meta = data["meta"]
    hs = data["highlights"]
    my = resolve_player(meta, args.player) if args.player else None
    out_dir = OUT / demo_slug(meta, meta.get("demo", ""))
    clips = {k: {"file": "clips/" + v["file"], **v} for k, v in read_manifest(out_dir).items()}
    index = build_report(data, my["name"] if my else None, out_root=OUT, clips=clips)
    score = meta.get("score", {})
    print()
    print(f"Карта: {meta.get('map')} · раундов: {meta.get('rounds')} · килов: {meta.get('total_kills')} · счёт CT {score.get('CT', 0)} : {score.get('T', 0)} T · тикрейт {meta.get('tickrate')}")
    print(f"Хайлайтов: {len(hs)} · клипов в папке: {len(clips)} · правил: {meta.get('rules')}")
    print(f"Отчёт: {index}")
    shown = hs if not my else [h for h in hs if h["steamid"] == my["steamid"]]
    print(f"\n{'Хайлайты ' + my['name'] if my else 'Топ-' + str(args.top)} ({len(shown)}):")
    for h in shown[: args.top]:
        tags = " · ".join(tag_ru(t) for t in h["tags"] if t != "FUNNY DEATH")
        cut = f" · склейка −{h['cut_seconds']} с" if h.get("cut_seconds", 0) > 0.05 else ""
        print(f"  #{h['rank']:>2}  R{h['round']:>2}  {KIND_RU.get(h['kind'], h['kind']):<14} {h['team']:<2} {h['start_clock']}–{h['end_clock']} ({h['duration']:>4.1f} c{cut})  {tags}")
        ks = h.get("kills") or []
        if ks:
            print("        " + " ; ".join(f"{k['weapon']}{'(' + ','.join(k['tags']) + ')' if k['tags'] else ''} -> {k['victim']}" for k in ks))
        if h.get("funny"):
            f = h["funny"]
            print(f"        смешная смерть: {f['weapon']} {'от ' + f['attacker'] if f['attacker'] else '(сам себя)'}")
        print(f"        id: {h['id']}   сегменты: {h['segments']}")
    if args.open:
        webbrowser.open(index.resolve().as_uri())


def cmd_cut(args):
    data = get_or_analyze(args.demo)
    meta = data["meta"]
    sids = []
    for q in (args.players or "").split(","):
        if q.strip():
            sids.append(resolve_player(meta, q.strip())["steamid"])
    if not sids:
        raise SystemExit("Укажи --players: ник или steamid через запятую")
    type_keys = [c["key"] for c in CATEGORIES]
    if args.types:
        wanted = [x.strip() for x in args.types.split(",") if x.strip()]
        bad = [x for x in wanted if x not in type_keys]
        if bad:
            raise SystemExit(f"Неизвестные типы: {', '.join(bad)}. Доступны: {', '.join(type_keys)}")
        cats = wanted
    else:
        cats = list(DEFAULT_CATEGORIES)
    print(f"[cut] игроки: {', '.join(resolve_player(meta, s)['name'] for s in sids)}; типы: {', '.join(cats)}; качество: {QUALITY[args.quality]['label']}")
    last = {"msg": ""}

    def progress(frac, stage, msg):
        line = f"[{int(frac * 100):>3}%] {msg}"
        if msg != last["msg"] or stage != last.get("stage"):
            print(line, flush=True)
            last["msg"] = msg
            last["stage"] = stage

    t0 = time.time()
    res = run_cut_job(data, sids, cats, args.quality, demo_name=args.demo.split("\\")[-1].split("/")[-1], progress=progress, cleanup=not args.keep_cache)
    print(f"\n[cut] готово за {int(time.time() - t0)} c · клипов: {len([r for r in res['results'] if r.get('file')])}/{len(res['results'])}")
    for r in res["results"]:
        if r.get("file"):
            print(f"  {r['status']:<4} clips/{r['file']}  {r['duration']} c · {r['size_mb']} МБ" + (f" · склейка −{r['cut_seconds']} c" if r.get("cut_seconds", 0) > 0.05 else ""))
        else:
            print(f"  ошибка: {r['id']} — {r.get('error')}")
    out_dir = res["out_dir"]
    print(f"Папка: {out_dir}")
    print(f"Отчёт: {out_dir}\\index.html")
    if args.open:
        webbrowser.open((OUT / res["slug"] / "index.html").resolve().as_uri())


def build_parser() -> argparse.ArgumentParser:
    p = argparse.ArgumentParser(prog="haylaytcs", description="HAYLAYTCS — машина хайлайтов из демок CS2/FACEIT")
    p.add_argument("--version", action="version", version=f"haylaytcs {__version__}")
    sub = p.add_subparsers(dest="cmd")

    w = sub.add_parser("web", help="локальная панель (по умолчанию)")
    w.add_argument("--port", type=int, default=8796)
    w.add_argument("--no-browser", action="store_true")
    w.set_defaults(func=cmd_web)

    s = sub.add_parser("scan", help="проанализировать демку и собрать HTML-отчёт")
    s.add_argument("demo")
    s.add_argument("--player", "-p")
    s.add_argument("--top", type=int, default=14)
    s.add_argument("--open", action="store_true")
    s.set_defaults(func=cmd_scan)

    c = sub.add_parser("cut", help="сразу нарезать клипы (без панели, прогресс в консоли)")
    c.add_argument("demo")
    c.add_argument("--players", "-p", required=True, help="ники или steamid через запятую")
    c.add_argument("--types", help="категории через запятую: " + ",".join(x["key"] for x in CATEGORIES) + " (по умолчанию все)")
    c.add_argument("--quality", choices=list(QUALITY.keys()), default="hevc26")
    c.add_argument("--keep-cache", action="store_true", help="не чистить work/ после нарезки")
    c.add_argument("--open", action="store_true")
    c.set_defaults(func=cmd_cut)
    return p


def main(argv=None):
    _fix_stdout()
    parser = build_parser()
    args = parser.parse_args(argv)
    if not getattr(args, "cmd", None):
        args = parser.parse_args(["web"])
    args.func(args)


if __name__ == "__main__":
    main()
