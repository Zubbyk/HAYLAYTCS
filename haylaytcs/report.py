"""Генерация HTML-отчёта HAYLAYTCS (single-file, без внешних зависимостей)."""

from __future__ import annotations

import html
import json
import pathlib
import re

from . import __version__
from .demo import OUT


def demo_slug(meta: dict, demo_path: str) -> str:
    mp = re.sub(r"[^a-z0-9_]+", "_", (meta.get("map") or "demo").lower())
    stem = pathlib.Path(demo_path).stem.lower()
    short = ""
    m = re.search(r"([0-9a-f]{8})-[0-9a-f]{4}-[0-9a-f]{4}", stem)
    if m:
        short = m.group(1)
    else:
        parts = [p for p in re.split(r"[-_]+", stem) if len(p) >= 6]
        short = parts[0][:8] if parts else "demo"
    return f"{mp}_{short}"


def build_report(
    analysis: dict,
    my_player: str | None = None,
    out_root: pathlib.Path | None = None,
    clips: dict | None = None,
    default_player: str | None = None,
) -> pathlib.Path:
    meta = analysis["meta"]
    highlights = analysis["highlights"]
    out_root = out_root or OUT
    slug = demo_slug(meta, meta.get("demo", ""))
    out_dir = out_root / slug
    out_dir.mkdir(parents=True, exist_ok=True)
    norm_clips: dict = {}
    for k, v in (clips or {}).items():
        rel = v.get("file", "")
        cand = out_dir / rel
        if not cand.exists() and rel and not rel.startswith("clips/"):
            cand = out_dir / "clips" / rel
            rel = "clips/" + rel
        if rel and cand.exists():
            norm_clips[k] = {**v, "file": rel}
    clips = norm_clips

    my_sid = None
    my_name = None
    if my_player:
        q = str(my_player).strip().lower()
        for pl in meta.get("players", []):
            if pl["name"].lower() == q or pl["steamid"] == q:
                my_sid, my_name = pl["steamid"], pl["name"]
                break

    payload = {
        "meta": {**meta, "version": __version__},
        "highlights": highlights,
        "clips": clips,
        "defaultPlayer": my_sid or default_player or "all",
        "myPlayerName": my_name,
    }
    data_json = json.dumps(payload, ensure_ascii=False).replace("</", "<\\/")
    title = f"HAYLAYTCS · {meta.get('map', 'CS2')} · {len(highlights)} хайлайтов"
    payload["meta"]["totalHighlights"] = len(highlights)

    html_text = TEMPLATE.replace("__TITLE__", html.escape(title)).replace("__DATA__", data_json)
    (out_dir / "index.html").write_text(html_text, encoding="utf-8")
    (out_dir / "highlights.json").write_text(json.dumps(payload, ensure_ascii=False, indent=1), encoding="utf-8")
    return out_dir / "index.html"


TEMPLATE = r"""<!doctype html>
<html lang="ru">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>__TITLE__</title>
<style>
:root{
  --bg:#07080d; --bg2:#0c0e17; --panel:rgba(18,21,33,.78); --panel-solid:#121521;
  --line:rgba(255,255,255,.075); --line2:rgba(255,255,255,.14);
  --txt:#f2f1ec; --mut:#9398ad; --dim:#62677c;
  --orange:#ff6a3d; --amber:#ffb13d; --pink:#ff3d7f; --violet:#8b6cff; --cyan:#3dd6ff; --green:#3ddc97;
  --ct:#4da3ff; --t:#ffb13d;
  --r:18px;
}
*{box-sizing:border-box}
html,body{margin:0;padding:0}
body{
  background:
    radial-gradient(900px 500px at 12% -8%, rgba(255,106,61,.16), transparent 60%),
    radial-gradient(800px 520px at 92% 0%, rgba(139,108,255,.14), transparent 62%),
    radial-gradient(700px 500px at 50% 110%, rgba(61,214,255,.06), transparent 60%),
    var(--bg);
  color:var(--txt);
  font-family:"Segoe UI Variable Display","Segoe UI",-apple-system,BlinkMacSystemFont,Roboto,Arial,sans-serif;
  font-size:15px;line-height:1.45;-webkit-font-smoothing:antialiased;
  min-height:100vh;
}
.mono{font-family:"Cascadia Mono","JetBrains Mono",Consolas,"Courier New",monospace}
.wrap{width:min(1180px,100%);margin:0 auto;padding:0 22px}
a{color:inherit}

/* ---------- top bar ---------- */
.top{display:flex;align-items:center;justify-content:space-between;padding:22px 0 6px;gap:12px;flex-wrap:wrap}
.brand{display:flex;align-items:center;gap:12px}
.logo{width:38px;height:38px;border-radius:11px;display:grid;place-items:center;
  background:linear-gradient(135deg,var(--orange),var(--pink) 60%,var(--violet));
  box-shadow:0 8px 26px rgba(255,106,61,.35);position:relative;overflow:hidden}
.logo svg{width:20px;height:20px}
.brand b{font-weight:800;letter-spacing:.14em;font-size:15px}
.brand small{display:block;color:var(--dim);font-size:11px;letter-spacing:.08em;margin-top:-2px}
.ver{font-size:11px;color:var(--mut);border:1px solid var(--line2);border-radius:999px;padding:4px 10px;background:rgba(255,255,255,.03)}

/* ---------- hero ---------- */
.hero{display:grid;grid-template-columns:1.5fr 1fr;gap:26px;align-items:end;padding:26px 0 8px}
.eyebrow{font-size:11.5px;letter-spacing:.22em;color:var(--orange);font-weight:700;text-transform:uppercase}
h1{font-size:clamp(28px,4.4vw,50px);line-height:1.04;margin:10px 0 12px;font-weight:800;letter-spacing:-.02em}
h1 .grad{background:linear-gradient(100deg,var(--amber),var(--orange) 45%,var(--pink));-webkit-background-clip:text;background-clip:text;color:transparent}
.sub{color:var(--mut);font-size:15px;max-width:640px}
.sub b{color:var(--txt);font-weight:600}
.scoreboard{background:var(--panel);border:1px solid var(--line);border-radius:22px;padding:18px 20px 16px;backdrop-filter:blur(10px);position:relative;overflow:hidden}
.scoreboard::before{content:"";position:absolute;inset:0;background:linear-gradient(120deg,rgba(77,163,255,.10),transparent 45%,rgba(255,177,61,.10));pointer-events:none}
.sb-row{display:flex;align-items:center;justify-content:space-between;gap:14px;position:relative}
.sb-team{display:flex;flex-direction:column;gap:2px}
.sb-team span{font-size:11px;letter-spacing:.18em;color:var(--dim);font-weight:700}
.sb-team b{font-size:38px;line-height:1;font-weight:800;letter-spacing:-.02em}
.sb-ct b{color:var(--ct)} .sb-t b{color:var(--t)} .sb-t{align-items:flex-end}
.sb-mid{text-align:center;color:var(--dim);font-size:11px;letter-spacing:.14em;font-weight:700}
.sb-map{font-size:13px;color:var(--txt);letter-spacing:.06em;margin-bottom:2px;font-weight:700}
.sb-note{margin-top:12px;padding-top:12px;border-top:1px solid var(--line);color:var(--mut);font-size:12px;display:flex;gap:8px;flex-wrap:wrap;position:relative}
.sb-note i{font-style:normal;color:var(--dim)}

/* ---------- stats ---------- */
.stats{display:grid;grid-template-columns:repeat(4,1fr);gap:12px;margin:22px 0 6px}
.stat{background:var(--panel);border:1px solid var(--line);border-radius:16px;padding:14px 16px;min-height:82px;display:flex;flex-direction:column;justify-content:space-between;position:relative;overflow:hidden}
.stat::after{content:"";position:absolute;left:0;top:0;bottom:0;width:3px;background:var(--accent,var(--orange));opacity:.85}
.stat em{font-style:normal;font-size:11px;letter-spacing:.14em;color:var(--dim);text-transform:uppercase;font-weight:700}
.stat b{font-size:26px;font-weight:800;letter-spacing:-.01em;line-height:1.1;display:block;margin-top:6px}
.stat small{color:var(--mut);font-size:12px;font-weight:500;letter-spacing:0}

/* ---------- filters ---------- */
.filters{position:sticky;top:0;z-index:20;margin:18px -22px 0;padding:12px 22px;display:flex;flex-direction:column;gap:10px;
  background:rgba(7,8,13,.82);backdrop-filter:blur(14px);border-bottom:1px solid transparent;transition:border-color .2s}
.filters.stuck{border-color:var(--line)}
.frow{display:flex;gap:8px;align-items:center;overflow-x:auto;scrollbar-width:none;padding-bottom:2px}
.frow::-webkit-scrollbar{display:none}
.flabel{flex:0 0 auto;font-size:10.5px;letter-spacing:.16em;color:var(--dim);font-weight:700;text-transform:uppercase;padding-right:4px;width:64px}
.chip{flex:0 0 auto;appearance:none;border:1px solid var(--line);background:rgba(255,255,255,.035);color:var(--mut);
  border-radius:999px;padding:7px 13px;font:inherit;font-size:13px;font-weight:600;cursor:pointer;display:inline-flex;align-items:center;gap:7px;
  transition:background .16s,color .16s,border-color .16s,transform .16s}
.chip:hover{color:var(--txt);border-color:var(--line2);transform:translateY(-1px)}
.chip .cnt{font-size:11px;color:var(--dim);font-weight:700}
.chip.on{background:var(--txt);color:#0b0c12;border-color:var(--txt)}
.chip.on .cnt{color:rgba(11,12,18,.6)}
.chip.me::before{content:"";width:7px;height:7px;border-radius:50%;background:var(--green);box-shadow:0 0 0 3px rgba(61,220,151,.18)}
.chip.on.me::before{background:#0b8f5c;box-shadow:none}
.chip.me.on::after{content:"ты";font-size:10px;letter-spacing:.08em;color:rgba(11,12,18,.55);font-weight:800}

/* ---------- cards ---------- */
.list{display:flex;flex-direction:column;gap:14px;padding:20px 0 10px}
.card{position:relative;background:var(--panel);border:1px solid var(--line);border-radius:var(--r);padding:18px 20px 16px 18px;
  display:grid;grid-template-columns:70px 1fr;gap:14px;overflow:hidden;
  transition:border-color .2s,transform .2s,box-shadow .2s;animation:cardIn .45s cubic-bezier(.2,.8,.2,1) both}
.card:hover{border-color:var(--line2);transform:translateY(-2px);box-shadow:0 18px 40px -22px rgba(0,0,0,.8)}
.card.me{border-color:rgba(255,177,61,.30);background:linear-gradient(180deg,rgba(255,177,61,.055),rgba(18,21,33,.78) 42%)}
.card.me::before{content:"";position:absolute;left:0;top:0;bottom:0;width:3px;background:linear-gradient(180deg,var(--amber),var(--orange),var(--pink))}
.card.top1{border-color:rgba(255,177,61,.34)}
.card::after{content:"";position:absolute;right:-70px;top:-70px;width:220px;height:220px;border-radius:50%;
  background:radial-gradient(circle,var(--glow,rgba(255,106,61,.10)),transparent 65%);pointer-events:none;opacity:.9}
@keyframes cardIn{from{opacity:0;transform:translateY(14px)}to{opacity:1;transform:none}}

.rank{display:flex;flex-direction:column;align-items:center;gap:8px;padding-top:2px}
.rank b{font-size:30px;line-height:1;font-weight:800;letter-spacing:-.03em;color:var(--dim)}
.rank b::before{content:"#";font-size:15px;color:var(--dim);vertical-align:top;margin-right:1px;font-weight:700}
.card.top1 .rank b{background:linear-gradient(135deg,#ffe08a,var(--amber),var(--orange));-webkit-background-clip:text;background-clip:text;color:transparent}
.card.top2 .rank b{background:linear-gradient(135deg,#f4f6ff,#9fb0d8);-webkit-background-clip:text;background-clip:text;color:transparent}
.card.top3 .rank b{background:linear-gradient(135deg,#ffc7a3,#e0784a);-webkit-background-clip:text;background-clip:text;color:transparent}
.dur{font-size:11px;color:var(--dim);font-weight:700;letter-spacing:.04em}

.body{min-width:0}
.head{display:flex;align-items:center;gap:9px;flex-wrap:wrap}
.player{font-weight:800;font-size:16.5px;letter-spacing:.01em}
.team{font-size:10.5px;font-weight:800;letter-spacing:.1em;padding:3px 7px;border-radius:6px}
.team.CT{color:var(--ct);background:rgba(77,163,255,.12);border:1px solid rgba(77,163,255,.25)}
.team.T{color:var(--t);background:rgba(255,177,61,.12);border:1px solid rgba(255,177,61,.25)}
.you{font-size:10.5px;font-weight:800;letter-spacing:.12em;padding:3px 8px;border-radius:6px;color:#0b0c12;background:linear-gradient(120deg,var(--amber),var(--orange));text-transform:uppercase}
.hmeta{margin-left:auto;display:flex;align-items:center;gap:10px;color:var(--mut);font-size:12.5px;white-space:nowrap}
.hmeta b{color:var(--txt);font-weight:700}
.dot{width:3px;height:3px;border-radius:50%;background:var(--dim)}

.summary{display:flex;align-items:center;gap:10px;flex-wrap:wrap;margin:12px 0 12px}
.kind{font-size:24px;font-weight:800;letter-spacing:-.01em;line-height:1;display:inline-flex;align-items:center;gap:8px}
.kind.multi{background:linear-gradient(100deg,var(--amber),var(--orange));-webkit-background-clip:text;background-clip:text;color:transparent}
.kind.ace{background:linear-gradient(100deg,#fff1a8,var(--amber),var(--orange),var(--pink));-webkit-background-clip:text;background-clip:text;color:transparent}
.kind.clutch{color:#c9b6ff}
.kind.defuse{color:var(--cyan)}
.kind.funny{color:#ff8fc0}
.kind.knife{color:#ffd9a8}
.kind.awp{color:#a8e2ff}
.kind.single{color:#cfd4e6}
.tags{display:flex;gap:6px;flex-wrap:wrap}
.tag{font-size:10.5px;font-weight:800;letter-spacing:.09em;padding:4px 8px;border-radius:7px;text-transform:uppercase;
  color:var(--tc,var(--amber));background:var(--tb,rgba(255,177,61,.10));border:1px solid var(--tbr,rgba(255,177,61,.22));white-space:nowrap}
.tag.c{--tc:#c9b6ff;--tb:rgba(139,108,255,.13);--tbr:rgba(139,108,255,.28)}
.tag.d{--tc:var(--cyan);--tb:rgba(61,214,255,.10);--tbr:rgba(61,214,255,.25)}
.tag.h{--tc:#ff8f6b;--tb:rgba(255,106,61,.11);--tbr:rgba(255,106,61,.26)}
.tag.n{--tc:#cfd4e6;--tb:rgba(255,255,255,.05);--tbr:rgba(255,255,255,.12)}
.tag.f{--tc:#ff9ac6;--tb:rgba(255,143,192,.10);--tbr:rgba(255,143,192,.26)}
.backlink{text-decoration:none;font-size:12.5px;font-weight:700;color:var(--mut);border:1px solid var(--line2);border-radius:999px;padding:7px 13px;background:rgba(255,255,255,.03);margin-right:auto}
.backlink:hover{color:var(--txt);border-color:rgba(255,255,255,.28)}

.feed{display:flex;flex-direction:column;gap:7px}
.kill{display:flex;align-items:center;gap:9px;min-width:0;font-size:13.5px}
.kill .when{flex:0 0 46px;color:var(--dim);font-size:11.5px;text-align:right}
.wp{flex:0 0 auto;font-size:11px;font-weight:800;letter-spacing:.05em;padding:3px 8px;border-radius:6px;
  background:rgba(255,255,255,.06);border:1px solid var(--line);color:#dfe2ee;white-space:nowrap}
.wp.knife{color:#ffd9a8;border-color:rgba(255,177,61,.3);background:rgba(255,177,61,.08)}
.wp.awp{color:#a8e2ff;border-color:rgba(61,214,255,.3);background:rgba(61,214,255,.08)}
.wp.nade{color:#b8f5c8;border-color:rgba(61,220,151,.3);background:rgba(61,220,151,.08)}
.arrow{color:var(--dim);flex:0 0 auto}
.victim{font-weight:700;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;min-width:0}
.ktags{display:flex;gap:4px;flex:0 0 auto}
.kt{font-size:9.5px;font-weight:800;letter-spacing:.06em;padding:2px 5px;border-radius:5px;background:rgba(255,255,255,.07);color:var(--mut);border:1px solid var(--line)}
.kt.hs{color:#ffd28a;border-color:rgba(255,177,61,.28);background:rgba(255,177,61,.08)}
.kt.wb{color:#c9b6ff;border-color:rgba(139,108,255,.3);background:rgba(139,108,255,.1)}
.kt.ns{color:#a8e2ff;border-color:rgba(61,214,255,.3);background:rgba(61,214,255,.08)}
.defuse-line{display:flex;align-items:center;gap:9px;font-size:13.5px;color:var(--mut)}
.defuse-line b{color:var(--cyan);font-weight:800;letter-spacing:.08em;font-size:11px}

.foot{display:flex;align-items:center;gap:10px;flex-wrap:wrap;margin-top:13px;padding-top:11px;border-top:1px dashed var(--line);color:var(--dim);font-size:11.5px}
.foot .ticks b{color:var(--mut);font-weight:600}
.copy{margin-left:auto;appearance:none;border:1px solid var(--line2);background:rgba(255,255,255,.04);color:var(--mut);border-radius:9px;
  padding:6px 11px;font:inherit;font-size:12px;font-weight:600;cursor:pointer;display:inline-flex;align-items:center;gap:6px;transition:.16s}
.copy:hover{color:var(--txt);border-color:rgba(255,255,255,.28);background:rgba(255,255,255,.07)}
.copy svg{width:13px;height:13px}
.copy.ok{color:var(--green);border-color:rgba(61,220,151,.4)}
.actions{margin-left:auto;display:flex;align-items:center;gap:8px}
.actions .copy{margin-left:0}
.watch{appearance:none;text-decoration:none;border:1px solid rgba(255,177,61,.45);color:#0b0c12;border-radius:9px;
  padding:6px 12px;font-size:12px;font-weight:800;letter-spacing:.02em;display:inline-flex;align-items:center;gap:6px;
  background:linear-gradient(120deg,var(--amber),var(--orange));box-shadow:0 8px 22px -12px rgba(255,106,61,.8);transition:.16s}
.watch:hover{transform:translateY(-1px);filter:brightness(1.06)}
.watch svg{width:11px;height:11px}

.empty{padding:50px 20px;text-align:center;color:var(--mut);border:1px dashed var(--line2);border-radius:var(--r);margin-top:20px}
.empty b{display:block;color:var(--txt);font-size:17px;margin-bottom:4px}
.footnote{margin:26px 0 40px;color:var(--dim);font-size:12px;display:flex;justify-content:space-between;gap:12px;flex-wrap:wrap;border-top:1px solid var(--line);padding-top:18px}
.footnote b{color:var(--mut);font-weight:600}
.toast{position:fixed;left:50%;bottom:26px;transform:translate(-50%,20px);background:var(--txt);color:#0b0c12;font-weight:700;font-size:13px;
  padding:10px 16px;border-radius:12px;opacity:0;pointer-events:none;transition:.2s;z-index:99;box-shadow:0 14px 40px rgba(0,0,0,.5)}
.toast.on{opacity:1;transform:translate(-50%,0)}

@media (max-width:860px){
  .hero{grid-template-columns:1fr;gap:16px}
  .stats{grid-template-columns:repeat(2,1fr)}
  .scoreboard{max-width:none}
}
@media (max-width:560px){
  .wrap{padding:0 14px}
  .filters{margin:14px -14px 0;padding:10px 14px}
  .flabel{display:none}
  .card{grid-template-columns:44px 1fr;padding:14px 13px 13px 11px;gap:9px}
  .rank b{font-size:23px}
  .rank b::before{font-size:12px}
  .hmeta{margin-left:0;width:100%;white-space:normal}
  .head .hmeta{margin-left:0}
  .summary{margin:10px 0}
  .kind{font-size:21px}
  .kill{gap:7px;font-size:13px}
  .kill .when{flex-basis:38px;font-size:10.5px}
  .wp{padding:2px 6px;font-size:10px}
  h1{font-size:29px}
  .stat b{font-size:22px}
}
@media (prefers-reduced-motion:reduce){
  *{animation:none!important;transition:none!important}
}
</style>
</head>
<body>
<div class="wrap">
  <header class="top">
    <div class="brand">
      <div class="logo" aria-hidden="true">
        <svg viewBox="0 0 24 24" fill="none"><path d="M13 2 4.5 13.5H11L9.5 22 19.5 9.5H13L13 2Z" fill="#fff"/></svg>
      </div>
      <div>
        <b>HAYLAYTCS</b>
        <small>машина хайлайтов из демок</small>
      </div>
    </div>
    <div class="ver mono" id="ver"></div>
  </header>

  <section class="hero">
    <div>
      <div class="eyebrow" id="eyebrow">ХАЙЛАЙТЫ ИЗ ДЕМКИ</div>
      <h1 id="h1"></h1>
      <div class="sub" id="sub"></div>
    </div>
    <div class="scoreboard" id="scoreboard"></div>
  </section>

  <section class="stats" id="stats"></section>

  <section class="filters" id="filters">
    <div class="frow" id="players"></div>
    <div class="frow" id="kinds"></div>
  </section>

  <main class="list" id="list"></main>
  <div class="empty" id="empty" hidden><b>Ничего не нашлось</b>Попробуй другой фильтр или сбрось выбор игрока.</div>

  <footer class="footnote">
    <div><b>HAYLAYTCS</b> · прототип · анализ демки локальный, файлы никуда не отправляются</div>
    <div id="footr"></div>
  </footer>
</div>
<div class="toast" id="toast">Скопировано</div>

<script id="data" type="application/json">__DATA__</script>
<script>
(function(){
  const DATA = JSON.parse(document.getElementById('data').textContent);
  const META = DATA.meta, HL = DATA.highlights;
  const $ = id => document.getElementById(id);
  const state = { player: DATA.defaultPlayer || 'all', kind: 'all' };

  const KIND_RU = { '3K':'3K', '4K':'4K', 'ACE':'ACE', '2K':'2K', 'CLUTCH':'КЛАТЧ', 'DEFUSE':'ДЕФЬЮЗ', 'OPENING':'ПЕРВЫЙ КИЛ', 'WINNING':'ПОБЕДНЫЙ КИЛ', 'KNIFE':'НОЖ', 'AWP':'AWP', 'FUNNY':'СМЕШНАЯ СМЕРТЬ' };
  const TAG_RU = {
    'ROUND-WINNING KILL':'ПОБЕДНЫЙ КИЛ', 'ALL HEADSHOTS':'ВСЕ В ГОЛОВУ', 'OPENING KILL':'ПЕРВЫЙ КИЛ РАУНДА',
    'DEFUSE':'ДЕФЬЮЗ', 'WALLBANG':'ПРОСТРЕЛ', 'THROUGH SMOKE':'ЧЕРЕЗ ДЫМ', 'NO-SCOPE':'НОУСКОУП',
    'BLINDED':'ОСЛЕПЛЁН', 'KNIFE':'НОЖ', 'PLANTED':'БОМБА ЗАЛОЖЕНА', 'ZEUS':'ЗЕВС', 'AWP':'AWP',
    'IN-AIR':'В ПРЫЖКЕ', 'SELF-KILL':'САМ СЕБЯ', 'TEAMKILL':'ТИММКИЛ', 'GRENADE':'ГРАНАТА'
  };
  const KILL_TAG_RU = { HS:'В ГОЛОВУ', NS:'НОУСКОУП', WB:'ПРОСТРЕЛ', SMOKE:'ДЫМ', BLIND:'ОСЛЕПЛЁН', AIR:'В ПРЫЖКЕ' };
  const esc = s => String(s).replace(/[&<>"']/g, c => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
  const tagRu = t => t.startsWith('CLUTCH') ? 'КЛАТЧ ' + t.slice(7) : (TAG_RU[t] || t);
  const kindClass = k => ({'ACE':'ace','4K':'multi','3K':'multi','2K':'multi','CLUTCH':'clutch','DEFUSE':'defuse','FUNNY':'funny','KNIFE':'knife','AWP':'awp'}[k] || 'single');
  const kindLabel = k => KIND_RU[k] || k;
  function clipOffset(h, tick){
    const segs = h.segments || [[h.start_tick, h.end_tick]];
    let acc = 0;
    for (let i = 0; i < segs.length; i++) {
      const [s, e] = segs[i];
      if (tick <= e) return acc + Math.max(0, tick - s) / (META.tickrate || 64);
      acc += (e - s) / (META.tickrate || 64);
    }
    return acc;
  }
  const fmtClock = tick => { const s = Math.max(0, Math.round(tick / (META.tickrate||64))); return String(Math.floor(s/60)).padStart(2,'0') + ':' + String(s%60).padStart(2,'0'); };
  const plural = (n, one, few, many) => { const a = Math.abs(n) % 100, b = a % 10; return n + ' ' + (a > 10 && a < 20 ? many : b === 1 ? one : b >= 2 && b <= 4 ? few : many); };
  const teamName = t => t === 'CT' ? 'CT' : (t === 'T' ? 'T' : t || '—');

  /* ---------- header ---------- */
  $('ver').textContent = 'v' + META.version;
  if (/^https?:/.test(location.protocol) && location.pathname.indexOf('/view/') === 0) {
    const a = document.createElement('a');
    a.className = 'backlink'; a.href = '/'; a.textContent = '← В панель';
    document.querySelector('.top').insertBefore(a, document.querySelector('.ver'));
  }
  const scoreCT = META.score?.CT ?? 0, scoreT = META.score?.T ?? 0;
  const hlWord = plural(HL.length, 'хайлайт', 'хайлайта', 'хайлайтов');
  document.title = 'HAYLAYTCS · ' + (META.map || 'CS2') + ' · ' + hlWord;
  $('h1').innerHTML = esc(META.map || 'CS2') + ' — <span class="grad">' + hlWord + '</span>';
  const myName = DATA.myPlayerName;
  $('sub').innerHTML = (META.server ? '<b>' + esc(META.server.replace('register to play here','').trim() || META.server) + '</b> · ' : '') +
    '<b>' + plural(META.rounds || 0, 'раунд', 'раунда', 'раундов') + '</b>' + (META.knife_round ? ' (включая ножевой)' : '') + ' · <b>' + (META.total_kills || 0) + '</b> килов' +
    (myName ? ' · твой ник <b>' + esc(myName) + '</b> — кликай по карточкам, чтобы прикинуть, что записывать' : ' · выбери игрока в фильтре');

  $('scoreboard').innerHTML =
    '<div class="sb-row">' +
      '<div class="sb-team sb-ct"><span>CT</span><b>' + scoreCT + '</b></div>' +
      '<div class="sb-mid"><div class="sb-map mono">' + esc((META.map||'').toUpperCase()) + '</div>СЧЁТ ПО РАУНДАМ</div>' +
      '<div class="sb-team sb-t"><span>T</span><b>' + scoreT + '</b></div>' +
    '</div>' +
    '<div class="sb-note"><span><i>раундов:</i> ' + (META.rounds||0) + '</span><span><i>килов:</i> ' + (META.total_kills||0) + '</span><span><i>тикрейт:</i> ' + (META.tickrate||64) + '</span><span><i>демка:</i> ' + esc((META.demo||'').split(/[\\/]/).pop()) + '</span></div>';

  /* ---------- stats ---------- */
  const mine = HL.filter(h => h.steamid === DATA.defaultPlayer);
  const best = (mine.length ? mine : HL)[0];
  const totalDur = HL.reduce((a,h) => a + h.duration, 0);
  const multi = HL.filter(h => ['3K','4K','ACE'].includes(h.kind)).length;
  const cards = [
    { e:'Хайлайтов всего', b: HL.length, s: multi + ' из них — 3K и выше', c:'var(--orange)' },
    myName ? { e:'У тебя, ' + esc(myName), b: mine.length, s: mine.length ? 'лучший: ' + kindLabel(mine[0].kind) + ' · раунд ' + mine[0].round : 'пока пусто', c:'var(--green)' } : { e:'Игроков в демке', b: META.players.length, s:'выбери своего в фильтре', c:'var(--green)' },
    best ? { e:'Топ-момент', b: kindLabel(best.kind), s: best.player + ' · раунд ' + best.round + ' · ' + best.score + ' очк.', c:'var(--violet)' } : null,
    { e:'Суммарно клипов', b: Math.round(totalDur/60) + ' мин', s: 'в среднем ' + (HL.length ? (totalDur/HL.length).toFixed(1) : '0') + ' с на хайлайт', c:'var(--cyan)' },
  ].filter(Boolean);
  $('stats').innerHTML = cards.map(c => '<div class="stat" style="--accent:' + c.c + '"><em>' + c.e + '</em><div><b>' + c.b + '</b><small>' + c.s + '</small></div></div>').join('');

  /* ---------- filters ---------- */
  const countByPlayer = {}, countByKind = {};
  HL.forEach(h => { countByPlayer[h.steamid] = (countByPlayer[h.steamid]||0) + 1; countByKind[h.kind] = (countByKind[h.kind]||0) + 1; });
  const players = [...META.players].sort((a,b) => (countByPlayer[b.steamid]||0) - (countByPlayer[a.steamid]||0));
  function renderFilters(){
    let html = '<span class="flabel">Игрок</span>';
    html += '<button class="chip' + (state.player === 'all' ? ' on' : '') + '" data-player="all">Все игроки <span class="cnt">' + HL.length + '</span></button>';
    players.forEach(p => {
      const isMe = p.steamid === DATA.defaultPlayer;
      html += '<button class="chip' + (state.player === p.steamid ? ' on' : '') + (isMe ? ' me' : '') + '" data-player="' + p.steamid + '">' + esc(p.name) + ' <span class="cnt">' + (countByPlayer[p.steamid]||0) + '</span></button>';
    });
    $('players').innerHTML = html;
    const kindOrder = ['ACE','4K','3K','2K','CLUTCH','DEFUSE','KNIFE','AWP','FUNNY','WINNING','OPENING'];
    let kh = '<span class="flabel">Тип</span><button class="chip' + (state.kind === 'all' ? ' on' : '') + '" data-kind="all">Любой</button>';
    kindOrder.forEach(k => { if (countByKind[k]) kh += '<button class="chip' + (state.kind === k ? ' on' : '') + '" data-kind="' + k + '">' + esc(kindLabel(k)) + ' <span class="cnt">' + countByKind[k] + '</span></button>'; });
    $('kinds').innerHTML = kh;
  }

  /* ---------- cards ---------- */
  function killRow(k, h){
    const w = (k.weapon_raw || '').toLowerCase();
    let wcls = 'wp';
    if (w.startsWith('knife')) wcls += ' knife'; else if (w.startsWith('awp')) wcls += ' awp';
    else if (['hegrenade','molotov','incgrenade','inferno','flashbang','smokegrenade','decoy'].includes(w)) wcls += ' nade';
    const rel = clipOffset(h, k.tick);
    const tags = (k.tags || []).map(t => '<span class="kt ' + esc(t.toLowerCase()) + '">' + esc(KILL_TAG_RU[t] || t) + '</span>').join('');
    return '<div class="kill"><span class="when mono">+' + rel.toFixed(1) + 's</span><span class="' + wcls + '">' + esc(k.weapon) + '</span>' +
      '<span class="arrow">→</span><span class="victim">' + esc(k.victim) + '</span><span class="ktags">' + tags + '</span></div>';
  }
  function tagClass(t){
    if (t.startsWith('CLUTCH')) return 'tag c';
    if (t === 'DEFUSE') return 'tag d';
    if (['FUNNY DEATH','SELF-KILL','TEAMKILL','GRENADE','IN-AIR'].includes(t)) return 'tag f';
    if (['OPENING KILL','ROUND-WINNING KILL','WALLBANG','NO-SCOPE','THROUGH SMOKE','BLINDED','ZEUS'].includes(t)) return 'tag h';
    if (['ALL HEADSHOTS','KNIFE','AWP','PLANTED'].includes(t)) return 'tag';
    return 'tag n';
  }
  function cardHtml(h, i){
    const isMe = h.steamid === DATA.defaultPlayer;
    const cls = 'card' + (isMe ? ' me' : '') + (h.rank === 1 ? ' top1' : h.rank === 2 ? ' top2' : h.rank === 3 ? ' top3' : '');
    let feed;
    if (h.kills.length) {
      feed = h.kills.map(k => killRow(k, h)).join('');
    } else if (h.funny) {
      const f = h.funny;
      feed = '<div class="defuse-line"><span class="wp nade">' + esc(f.weapon) + '</span><span class="arrow">' + (f.attacker ? '←' : '×') + '</span><b>СМЕШНАЯ СМЕРТЬ</b><span class="victim">' + (f.attacker ? 'от ' + esc(f.attacker) : 'сам себя') + '</span></div>';
    } else {
      feed = '<div class="defuse-line"><span class="wp nade">DEFUSE</span><span class="arrow">→</span><b>БОМБА ОБЕЗВРЕЖЕНА</b><span class="victim">' + esc(h.player) + '</span></div>';
    }
    let tags = '';
    if ((h.cut_seconds || 0) > 0.05) tags += '<span class="tag c" title="Пустое время между килами вырезано, склейка встык">склейка −' + h.cut_seconds.toFixed(1) + ' с</span>';
    tags += h.tags.filter(t => t !== 'FUNNY DEATH').map(t => '<span class="' + tagClass(t) + '">' + esc(tagRu(t)) + '</span>').join('');
    const copyPayload = JSON.stringify({ id: h.id, player: h.player, round: h.round, kind: h.kind, start_tick: h.start_tick, end_tick: h.end_tick, start: h.start_clock, end: h.end_clock });
    const clip = DATA.clips && DATA.clips[h.id];
    const watchBtn = clip ? '<a class="watch" href="' + esc(clip.file) + '" target="_blank" rel="noopener"><svg viewBox="0 0 24 24" fill="currentColor"><path d="M8 5v14l11-7z"/></svg>Смотреть клип</a>' : '';
    return '<article class="' + cls + '" style="animation-delay:' + Math.min(i * 35, 420) + 'ms" data-id="' + esc(h.id) + '">' +
      '<div class="rank"><b class="mono">' + h.rank + '</b><span class="dur mono">' + h.duration.toFixed(1) + ' с</span></div>' +
      '<div class="body">' +
        '<div class="head">' +
          '<span class="player">' + esc(h.player) + '</span>' +
          '<span class="team ' + esc(h.team || '') + '">' + teamName(h.team) + '</span>' +
          (isMe ? '<span class="you">ты</span>' : '') +
          '<span class="hmeta"><span>Раунд <b>' + h.round + '</b></span><span class="dot"></span><span class="mono">' + esc(h.start_clock) + ' – ' + esc(h.end_clock) + '</span></span>' +
        '</div>' +
        '<div class="summary"><span class="kind ' + kindClass(h.kind) + '">' + esc(kindLabel(h.kind)) + '</span><div class="tags">' + tags + '</div></div>' +
        '<div class="feed">' + feed + '</div>' +
        '<div class="foot">' +
          '<span class="ticks mono">тики <b>' + h.start_tick + '</b> → <b>' + h.end_tick + '</b></span>' +
          '<span class="dot"></span><span>окно ' + h.duration.toFixed(1) + ' с</span>' +
          '<span class="dot"></span><span>счёт ' + h.score + '</span>' +
          '<span class="actions">' + watchBtn +
          '<button class="copy" data-copy=\'' + esc(copyPayload) + '\' type="button"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect x="9" y="9" width="11" height="11" rx="2"/><path d="M5 15V6a2 2 0 0 1 2-2h9"/></svg>Тик-окно</button>' +
          '</span>' +
      '</div></article>';
  }

  function render(){
    const list = HL.filter(h => (state.player === 'all' || h.steamid === state.player) && (state.kind === 'all' || h.kind === state.kind));
    $('empty').hidden = list.length > 0;
    $('list').innerHTML = list.map(cardHtml).join('');
    const clipCount = Object.keys(DATA.clips || {}).length;
    $('footr').textContent = 'показано ' + list.length + ' из ' + HL.length + (clipCount ? ' · записано клипов: ' + clipCount : '');
    renderFilters();
  }

  document.addEventListener('click', e => {
    const p = e.target.closest('[data-player]');
    if (p) { state.player = p.dataset.player; render(); window.scrollTo({ top: $('filters').offsetTop - 4, behavior: 'smooth' }); return; }
    const k = e.target.closest('[data-kind]');
    if (k) { state.kind = k.dataset.kind; render(); return; }
    const c = e.target.closest('.copy');
    if (c) {
      const text = c.dataset.copy;
      const done = () => { c.classList.add('ok'); const old = c.lastChild.textContent; c.lastChild.textContent = 'Скопировано'; showToast('Тик-окно в буфере'); setTimeout(() => { c.classList.remove('ok'); c.lastChild.textContent = old; }, 1400); };
      if (navigator.clipboard && navigator.clipboard.writeText) navigator.clipboard.writeText(text).then(done).catch(() => fallbackCopy(text, done));
      else fallbackCopy(text, done);
    }
  });
  function fallbackCopy(text, done){
    const ta = document.createElement('textarea'); ta.value = text; ta.style.position = 'fixed'; ta.style.opacity = '0'; document.body.appendChild(ta); ta.select();
    try { document.execCommand('copy'); done(); } catch(err) { showToast('Не удалось скопировать'); }
    ta.remove();
  }
  let toastT;
  function showToast(msg){
    const t = $('toast'); t.textContent = msg; t.classList.add('on');
    clearTimeout(toastT); toastT = setTimeout(() => t.classList.remove('on'), 1600);
  }
  window.addEventListener('scroll', () => { $('filters').classList.toggle('stuck', window.scrollY > 120); }, { passive: true });
  render();
})();
</script>
</body>
</html>
"""
