"""Анализ CS2-демки v2: хайлайты, категории, сегменты с jump-cut'ами.

Правила (утверждены 28.12.2026):
- 2K+, клатчи 1vN, победные килы, первые килы, дефьюзы;
- AWP-килы: только 2K+ / ноускоуп / в прыжке (одиночный AWP-клип — если ноускоуп или в прыжке);
- ножевые килы в обычных раундах — да, ножевой раунд (в начале матча) — нет;
- смешные смерти (POV жертвы): сам себя / граната-молотов / тиммейт / через дым / ослеплённый /
  в прыжке (attacker in air);
- jump-cut: пауза между килами > 10 с → после кила 4 с, до следующего кила 5 с, середина вырезается;
  иначе серия идёт целиком.
"""

from __future__ import annotations

import bisect
import math
import re
from collections import defaultdict

TICKRATE = 64

# --- окна клипов (в тиках) -------------------------------------------------
PRE_TICKS = 5 * TICKRATE  # до первого кила
POST_TICKS = int(3.5 * TICKRATE)  # после последнего кила
CUT_GAP_TICKS = 10 * TICKRATE  # пауза больше 10 с → jump-cut
CUT_AFTER_TICKS = 4 * TICKRATE  # оставляем после кила перед склейкой
CUT_BEFORE_TICKS = 5 * TICKRATE  # оставляем до следующего кила после склейки
DEFUSE_PRE_TICKS = 9 * TICKRATE  # запас до дефьюза для отдельного клипа
ROUND_END_POST_TICKS = int(2.5 * TICKRATE)  # хвост после конца раунда
ROUND_END_INCLUDE_GAP = 6 * TICKRATE  # если раунд кончился рядом с килом — доклеиваем
MAX_TAIL_TICKS = 4 * TICKRATE  # дальше конца раунда не уходим
DEFUSE_ATTACH_TICKS = 12 * TICKRATE  # дефьюз приклеиваем к серии, если пауза <= 12 с

WEAPON_NAMES = {
    "ak47": "AK-47", "m4a1": "M4A4", "m4a1_silencer": "M4A1-S", "awp": "AWP", "ssg08": "SSG 08",
    "aug": "AUG", "sg556": "SG 553", "famas": "FAMAS", "galilar": "Galil AR", "glock": "Glock-18",
    "usp_silencer": "USP-S", "hkp2000": "P2000", "p2000": "P2000", "p250": "P250", "deagle": "Desert Eagle",
    "revolver": "R8 Revolver", "fiveseven": "Five-SeveN", "tec9": "Tec-9", "cz75a": "CZ75-Auto",
    "elite": "Dual Berettas", "mac10": "MAC-10", "mp9": "MP9", "mp7": "MP7", "mp5sd": "MP5-SD",
    "ump45": "UMP-45", "p90": "P90", "bizon": "PP-Bizon", "nova": "Nova", "xm1014": "XM1014",
    "sawedoff": "Sawed-Off", "mag7": "MAG-7", "m249": "M249", "negev": "Negev", "taser": "Zeus x27",
    "hegrenade": "HE Grenade", "molotov": "Molotov", "incgrenade": "Incendiary", "inferno": "Molotov",
    "flashbang": "Flashbang", "smokegrenade": "Smoke", "decoy": "Decoy",
    "knife": "Knife", "knife_t": "Knife", "knife_canis": "Knife", "knife_ct": "Knife",
    "world": "Мир", "worldspawn": "Мир", "fall": "Падение", "trigger_hurt": "Урон",
}

GRENADE_WORDS = ("hegrenade", "molotov", "incgrenade", "inferno", "flashbang", "smokegrenade", "decoy", "fraggrenade")


def weapon_label(weapon: str) -> str:
    w = (weapon or "").lower()
    if w in WEAPON_NAMES:
        return WEAPON_NAMES[w]
    if w.startswith("knife"):
        return "Knife"
    if w.startswith("awp"):
        return "AWP"
    if "grenade" in w or w in ("molotov", "inferno"):
        return w.replace("_", " ").title()
    return w.replace("_", " ").upper() if w else "?"


def weapon_family(weapon: str) -> str:
    w = (weapon or "").lower()
    if w.startswith("knife"):
        return "knife"
    if w.startswith("awp"):
        return "awp"
    if w == "taser":
        return "zeus"
    if w in GRENADE_WORDS or "grenade" in w:
        return "grenade"
    if w in ("world", "worldspawn", "fall", "drown", "trigger_hurt"):
        return "world"
    return "gun"


def _sid(v) -> str:
    if v is None:
        return ""
    if isinstance(v, float) and math.isnan(v):
        return ""
    s = str(v).strip()
    if s.endswith(".0"):
        s = s[:-2]
    return "" if s.lower() in ("nan", "none", "") else s


def _bool(v) -> bool:
    try:
        if v is None:
            return False
        if isinstance(v, float) and math.isnan(v):
            return False
        return bool(v)
    except Exception:
        return False


def _int(v, default: int = 0) -> int:
    try:
        if v is None:
            return default
        if isinstance(v, float) and math.isnan(v):
            return default
        return int(v)
    except Exception:
        return default


def _norm_team(t) -> str:
    if t is None or (isinstance(t, float) and math.isnan(t)):
        return ""
    s = str(t).upper()
    if s in ("CT", "COUNTERTERRORIST", "COUNTERTERRORISTS"):
        return "CT"
    if s in ("T", "TERRORIST", "TERRORISTS"):
        return "T"
    return ""


def fmt_clock(tick: int, tickrate: int = TICKRATE) -> str:
    total = max(0, int(round(tick / tickrate)))
    return f"{total // 60:02d}:{total % 60:02d}"


def _slugify(name: str, steamid: str) -> str:
    s = re.sub(r"[^A-Za-z0-9_-]+", "", name or "")
    if not s:
        s = "p" + (steamid or "0")[-5:]
    return s[:24]


def build_segments(
    kills: list[dict],
    *,
    prev_tick: int,
    end_tick: int,
    winning: bool = False,
    clutch: int = 0,
    defuse_tick: int = 0,
) -> list[list[int]]:
    """Разбить килы игрока в раунде на сегменты записи с jump-cut'ами (12.28-правило)."""
    if not kills:
        return []
    clusters: list[list[dict]] = [[kills[0]]]
    for k in kills[1:]:
        if k["tick"] - clusters[-1][-1]["tick"] > CUT_GAP_TICKS:
            clusters.append([k])
        else:
            clusters[-1].append(k)

    segs: list[list[int]] = []
    for ci, cl_ks in enumerate(clusters):
        is_first = ci == 0
        is_last = ci == len(clusters) - 1
        s0 = cl_ks[0]["tick"] - (PRE_TICKS if is_first else CUT_BEFORE_TICKS)
        if is_first:
            s0 = max(s0, prev_tick)
        s0 = max(0, s0)
        e0 = cl_ks[-1]["tick"] + (POST_TICKS if is_last else CUT_AFTER_TICKS)
        if is_last:
            if winning or clutch or defuse_tick:
                e0 = max(e0, end_tick + ROUND_END_POST_TICKS)
            if defuse_tick:
                e0 = max(e0, defuse_tick + ROUND_END_POST_TICKS)
            if end_tick - cl_ks[-1]["tick"] <= ROUND_END_INCLUDE_GAP:
                e0 = max(e0, end_tick + TICKRATE)
            e0 = min(e0, end_tick + MAX_TAIL_TICKS)
            e0 = max(e0, s0 + 2 * TICKRATE)
        else:
            e0 = max(e0, s0 + 2 * TICKRATE)
            e0 = min(e0, end_tick + MAX_TAIL_TICKS)
        segs.append([int(s0), int(e0)])
    return segs


def _clip_stats(segments: list[list[int]], prev_tick: int = 0) -> dict:
    if not segments:
        return {"start_tick": 0, "end_tick": 0, "duration": 0.0, "cut_seconds": 0.0, "segments": []}
    dur = sum(e - s for s, e in segments) / TICKRATE
    span = (segments[-1][1] - segments[0][0]) / TICKRATE
    return {
        "start_tick": int(segments[0][0]),
        "end_tick": int(segments[-1][1]),
        "duration": round(dur, 1),
        "cut_seconds": round(max(0.0, span - dur), 1),
        "segments": [[int(s), int(e)] for s, e in segments],
    }


KIND_PRIORITY = ["multi", "clutch", "defuse", "knife", "awp", "winning", "opening"]


def analyze_demo(demo_path: str) -> dict:
    """Распарсить .dem и вернуть словарь с мета-инфой и списком хайлайтов v2."""
    from demoparser2 import DemoParser

    p = DemoParser(str(demo_path))
    header = p.parse_header()
    info = p.parse_player_info()

    players: dict[str, str] = {}
    for _, row in info.iterrows():
        s = _sid(row.get("steamid"))
        if s:
            players[s] = str(row.get("name") or "?")

    deaths = p.parse_event("player_death", other=["is_warmup_period"])
    if "is_warmup_period" in deaths.columns:
        deaths = deaths[~deaths["is_warmup_period"].fillna(False).astype(bool)]
    deaths = deaths.sort_values("tick").reset_index(drop=True)

    round_ends = p.parse_event("round_end")
    round_ends = round_ends[
        round_ends["winner"].apply(lambda w: _norm_team(w) != "") & (round_ends["round"].fillna(0).astype(int) >= 1)
    ].sort_values("tick").reset_index(drop=True)
    rounds = [
        {"round": _int(r.get("round")), "tick": _int(r.get("tick")), "winner": _norm_team(r.get("winner")),
         "reason": str(r.get("reason") or "")}
        for _, r in round_ends.iterrows()
    ]
    end_ticks = [r["tick"] for r in rounds]
    if not rounds:
        return {"meta": {"demo": str(demo_path), "map": header.get("map_name", "?"), "rounds": 0, "players": []},
                "highlights": []}

    # команды игроков: сэмпл в середине каждого раунда (учитывает смену сторон)
    sample_ticks = []
    prev = 0
    for r in rounds:
        sample_ticks.append(int((prev + r["tick"]) // 2))
        prev = r["tick"]
    team_at: dict[int, dict[str, str]] = {}
    try:
        tt = p.parse_ticks(["team_name"], ticks=sample_ticks)
        for _, row in tt.iterrows():
            tk = _int(row.get("tick"))
            s = _sid(row.get("steamid"))
            team = _norm_team(row.get("team_name"))
            if s and team:
                team_at.setdefault(tk, {})[s] = team
    except Exception:
        pass
    fallback_team: dict[str, str] = {}
    for _, row in info.iterrows():
        s = _sid(row.get("steamid"))
        tn = row.get("team_number")
        if s and tn is not None and not (isinstance(tn, float) and math.isnan(tn)):
            fallback_team[s] = {2: "CT", 3: "T"}.get(int(tn), "")

    last_end_tick = end_ticks[-1]
    deaths = deaths[deaths["tick"] <= last_end_tick]

    # реальные тики старта раундов (round_start нужен, чтобы отсечь килы в концовке раунда)
    try:
        rs = p.parse_event("round_start").sort_values("tick")
        rs_ticks = [_int(t) for t in rs["tick"].tolist()]
    except Exception:
        rs_ticks = []
    start_ticks: list[int] = []
    prev_end = 0
    for r in rounds:
        cand = [t for t in rs_ticks if prev_end < t <= r["tick"]]
        start_ticks.append(cand[0] if cand else prev_end)
        prev_end = r["tick"]

    def round_index_for_tick(tick: int):
        i = bisect.bisect_left(end_ticks, tick)
        if i >= len(end_ticks):
            return None
        if tick < start_ticks[i] or tick > end_ticks[i]:
            return None  # кил в «мёртвой» зоне после конца раунда — игнорируем
        return i

    deaths_by_round: dict[int, list[dict]] = defaultdict(list)
    for _, row in deaths.iterrows():
        idx = round_index_for_tick(_int(row.get("tick")))
        if idx is None:
            continue
        att = _sid(row.get("attacker_steamid"))
        deaths_by_round[idx].append(
            {
                "tick": _int(row.get("tick")),
                "attacker": att,
                "attacker_name": str(row.get("attacker_name")) if att else "",
                "victim": _sid(row.get("user_steamid")),
                "victim_name": str(row.get("user_name") or "?"),
                "weapon": str(row.get("weapon") or ""),
                "headshot": _bool(row.get("headshot")),
                "noscope": _bool(row.get("noscope")),
                "penetrated": _bool(row.get("penetrated")),
                "thrusmoke": _bool(row.get("thrusmoke")),
                "blind": _bool(row.get("attackerblind")),
                "inair": _bool(row.get("attackerinair")),
            }
        )

    def events_in_round(ev_df):
        out: dict[int, list[dict]] = defaultdict(list)
        if ev_df is None or not len(ev_df):
            return out
        for _, row in ev_df.iterrows():
            t = _int(row.get("tick"))
            idx = round_index_for_tick(t)
            if idx is None:
                continue
            d = row.to_dict()
            d["tick"] = t
            out[idx].append(d)
        return out

    defused_by_round = events_in_round(p.parse_event("bomb_defused"))
    planted_by_round = events_in_round(p.parse_event("bomb_planted"))

    highlights: list[dict] = []
    score = {"CT": 0, "T": 0}
    knife_rounds = set()
    team_by_round: dict[int, dict[str, str]] = {}

    def add_highlight(**kw):
        segs = kw.pop("segments")
        kw.update(_clip_stats(segs))
        kw["start_clock"] = fmt_clock(kw["start_tick"])
        kw["end_clock"] = fmt_clock(kw["end_tick"])
        highlights.append(kw)

    for idx, re_row in enumerate(rounds):
        rnd_no = re_row["round"]
        end_tick = re_row["tick"]
        prev_tick = rounds[idx - 1]["tick"] if idx > 0 else 0
        winner = re_row["winner"]
        reason = re_row["reason"]

        teams = dict(team_at.get(sample_ticks[idx], {}))
        for s in players:
            if s not in teams and fallback_team.get(s):
                teams[s] = fallback_team[s]
        team_by_round[idx] = teams

        round_deaths = deaths_by_round.get(idx, [])
        enemy_kills: list[dict] = []
        for k in round_deaths:
            att, vic = k["attacker"], k["victim"]
            at, vt = teams.get(att, ""), teams.get(vic, "")
            if att and vic and att != vic and at and vt and at != vt:
                enemy_kills.append(k)

        all_knife = bool(enemy_kills) and all(k["weapon"].lower().startswith("knife") for k in enemy_kills)
        if all_knife and idx == 0:
            knife_rounds.add(idx)
            continue  # ножевой раунд целиком пропускаем
        score[winner] = score.get(winner, 0) + 1

        # alive / клатчи
        alive = {s: True for s in teams}
        clutch: dict[str, int] = {}

        def check_last_alive():
            for tm in ("CT", "T"):
                members = [s for s, t in teams.items() if t == tm and alive.get(s, True)]
                if len(members) == 1:
                    cand = members[0]
                    if cand not in clutch:
                        enemies = sum(1 for s, t in teams.items() if t != tm and alive.get(s, True))
                        if enemies >= 1:
                            clutch[cand] = enemies

        kills_by_player: dict[str, list[dict]] = defaultdict(list)
        for k in round_deaths:
            att, vic = k["attacker"], k["victim"]
            at, vt = teams.get(att, ""), teams.get(vic, "")
            if att and vic and att != vic and at and vt and at != vt:
                kills_by_player[att].append(k)
            if vic in alive:
                alive[vic] = False
            check_last_alive()

        opening_sid = enemy_kills[0]["attacker"] if enemy_kills else ""
        opening_tick = enemy_kills[0]["tick"] if enemy_kills else 0
        last_kill = enemy_kills[-1] if enemy_kills else None
        winning_killer = ""
        if last_kill and reason.endswith("_killed") and teams.get(last_kill["attacker"]) == winner:
            winning_killer = last_kill["attacker"]
        valid_clutch = {
            s: n for s, n in clutch.items()
            if alive.get(s, False) and teams.get(s) == winner and len(kills_by_player.get(s, [])) >= 1
        }
        defuse_ticks = {
            _sid(e.get("user_steamid")): _int(e.get("tick"))
            for e in defused_by_round.get(idx, [])
            if _sid(e.get("user_steamid"))
        }
        plant_sids = {_sid(e.get("user_steamid")) for e in planted_by_round.get(idx, []) if _sid(e.get("user_steamid"))}

        # ---------------- килы игроков ----------------
        for s in set(kills_by_player) | set(valid_clutch) | set(defuse_ticks):
            ks = kills_by_player.get(s, [])
            n = len(ks)
            cl = valid_clutch.get(s, 0)
            defuse_tick = defuse_ticks.get(s, 0)
            pname = players.get(s) or (ks[0]["attacker_name"] if ks else "?")
            team = teams.get(s, "")
            slug = _slugify(pname, s)

            defuse_separate = bool(defuse_tick and (not ks or defuse_tick - ks[-1]["tick"] > DEFUSE_ATTACH_TICKS))
            defuse_attached = bool(defuse_tick and not defuse_separate)

            if ks:
                is_opening = opening_sid == s and ks[0]["tick"] == opening_tick
                is_winning = bool(winning_killer == s and ks[-1]["tick"] == last_kill["tick"])
                fams = {weapon_family(k["weapon"]) for k in ks}
                has_knife = "knife" in fams
                single_awp_special = bool(n == 1 and "awp" in fams and (ks[0]["noscope"] or ks[0]["inair"]))
                cl_attached = bool(cl and not defuse_separate)

                reasons = []
                if n >= 2:
                    reasons.append("multi")
                if cl_attached:
                    reasons.append("clutch")
                if defuse_attached:
                    reasons.append("defuse")
                if has_knife:
                    reasons.append("knife")
                if single_awp_special:
                    reasons.append("awp")
                if is_winning:
                    reasons.append("winning")
                if is_opening:
                    reasons.append("opening")

                if reasons:
                    if n >= 5:
                        kind, category = "ACE", "multi"
                    elif n == 4:
                        kind, category = "4K", "multi"
                    elif n == 3:
                        kind, category = "3K", "multi"
                    elif n == 2:
                        kind, category = "2K", "multi"
                    else:
                        primary = next((c for c in KIND_PRIORITY if c in reasons and c != "multi"), reasons[0])
                        category = primary
                        kind = {"clutch": "CLUTCH", "defuse": "DEFUSE", "knife": "KNIFE", "awp": "AWP",
                                "opening": "OPENING", "winning": "WINNING"}.get(primary, primary.upper())

                    tags: list[str] = []
                    base = {5: 110, 4: 80, 3: 55, 2: 25}.get(n, 18)
                    bonus = 0
                    if cl_attached:
                        tags.append(f"CLUTCH 1v{cl}")
                        bonus += 20 * cl
                    if defuse_attached:
                        tags.append("DEFUSE")
                        bonus += 45
                    if is_opening:
                        tags.append("OPENING KILL")
                        bonus += 15
                    if is_winning:
                        tags.append("ROUND-WINNING KILL")
                        bonus += 10
                    if n >= 2 and all(k["headshot"] for k in ks):
                        tags.append("ALL HEADSHOTS")
                        bonus += 10
                    if any(k["noscope"] for k in ks):
                        tags.append("NO-SCOPE")
                        bonus += 12
                    if any(k["penetrated"] for k in ks):
                        tags.append("WALLBANG")
                        bonus += 8
                    if any(k["thrusmoke"] for k in ks):
                        tags.append("THROUGH SMOKE")
                        bonus += 6
                    if any(k["blind"] for k in ks):
                        tags.append("BLINDED")
                        bonus += 8
                    if any(k["inair"] for k in ks):
                        tags.append("IN-AIR")
                        bonus += 6
                    if has_knife:
                        tags.append("KNIFE")
                        bonus += 8
                    if "awp" in fams:
                        tags.append("AWP")
                        bonus += 4
                    if "zeus" in fams:
                        tags.append("ZEUS")
                        bonus += 5
                    if s in plant_sids and (defuse_attached or cl_attached):
                        tags.append("PLANTED")

                    segs = build_segments(
                        ks, prev_tick=prev_tick, end_tick=end_tick,
                        winning=is_winning, clutch=cl if cl_attached else 0,
                        defuse_tick=defuse_tick if defuse_attached else 0,
                    )
                    kill_list = []
                    for k in ks:
                        ktags = []
                        if k["headshot"]:
                            ktags.append("HS")
                        if k["noscope"]:
                            ktags.append("NS")
                        if k["penetrated"]:
                            ktags.append("WB")
                        if k["thrusmoke"]:
                            ktags.append("SMOKE")
                        if k["blind"]:
                            ktags.append("BLIND")
                        if k["inair"]:
                            ktags.append("AIR")
                        kill_list.append({
                            "tick": k["tick"], "victim": k["victim_name"],
                            "weapon": weapon_label(k["weapon"]), "weapon_raw": k["weapon"], "tags": ktags,
                        })
                    add_highlight(
                        id=f"r{rnd_no:02d}_{slug}_{kind.lower()}",
                        round=rnd_no, player=pname, steamid=s, team=team,
                        kind=kind, category=category, reasons=reasons,
                        kills_count=n, kills=kill_list, tags=tags, score=base + bonus,
                        first_kill_tick=int(ks[0]["tick"]), last_kill_tick=int(ks[-1]["tick"]),
                        round_end_tick=int(end_tick), round_winner=winner,
                        clutch=cl if cl_attached else 0,
                        defuse_tick=int(defuse_tick) if defuse_attached else 0,
                        funny=None, segments=segs,
                    )

            # отдельный дефьюз (далеко от килов или килов не было)
            if defuse_separate:
                tags = ["DEFUSE"]
                reasons = ["defuse"]
                if cl:
                    tags.append(f"CLUTCH 1v{cl}")
                    reasons.append("clutch")
                if s in plant_sids:
                    tags.append("PLANTED")
                bonus = 45 + (20 * cl if cl else 0)
                s0 = max(prev_tick, defuse_tick - DEFUSE_PRE_TICKS)
                s0 = max(0, s0)
                e0 = min(end_tick + MAX_TAIL_TICKS, max(defuse_tick + ROUND_END_POST_TICKS, end_tick + TICKRATE))
                e0 = max(e0, s0 + 2 * TICKRATE)
                add_highlight(
                    id=f"r{rnd_no:02d}_{slug}_defuse",
                    round=rnd_no, player=pname, steamid=s, team=team,
                    kind="DEFUSE", category="defuse", reasons=reasons,
                    kills_count=0, kills=[], tags=tags, score=bonus,
                    first_kill_tick=int(defuse_tick), last_kill_tick=int(defuse_tick),
                    round_end_tick=int(end_tick), round_winner=winner,
                    clutch=cl if cl else 0, defuse_tick=int(defuse_tick), funny=None,
                    segments=[[int(s0), int(e0)]],
                )

        # ---------------- смешные смерти (POV жертвы) ----------------
        for k in round_deaths:
            att, vic = k["attacker"], k["victim"]
            if not vic:
                continue
            wtags: list[str] = []
            wfam = weapon_family(k["weapon"])
            if not att or att == vic or wfam == "world":
                wtags.append("SELF-KILL")
            else:
                if teams.get(att) and teams.get(att) == teams.get(vic):
                    wtags.append("TEAMKILL")
                if wfam == "grenade":
                    wtags.append("GRENADE")
            if k["thrusmoke"]:
                wtags.append("THROUGH SMOKE")
            if k["blind"]:
                wtags.append("BLINDED")
            if k["inair"]:
                wtags.append("IN-AIR")
            if not wtags:
                continue
            vname = players.get(vic) or k["victim_name"]
            vteam = teams.get(vic, "")
            vslug = _slugify(vname, vic)
            d_tick = k["tick"]
            s0 = max(0, prev_tick, d_tick - PRE_TICKS)
            e0 = d_tick + POST_TICKS
            if end_tick - d_tick <= ROUND_END_INCLUDE_GAP:
                e0 = max(e0, end_tick + TICKRATE)
            e0 = min(e0, end_tick + MAX_TAIL_TICKS)
            e0 = max(e0, s0 + 2 * TICKRATE)
            is_self = ("SELF-KILL" in wtags)
            funny = {
                "attacker": "" if is_self else (players.get(att) or k["attacker_name"] or "?"),
                "attacker_steamid": "" if is_self else att,
                "weapon": weapon_label(k["weapon"]),
                "weapon_raw": k["weapon"],
                "tags": wtags,
            }
            tags = ["FUNNY DEATH"] + wtags
            add_highlight(
                id=f"r{rnd_no:02d}_{vslug}_funny",
                round=rnd_no, player=vname, steamid=vic, team=vteam,
                kind="FUNNY", category="funny", reasons=["funny"],
                kills_count=0, kills=[], tags=tags,
                score=20 + 8 * len(wtags),
                first_kill_tick=int(d_tick), last_kill_tick=int(d_tick),
                round_end_tick=int(end_tick), round_winner=winner,
                clutch=0, defuse_tick=0, funny=funny,
                segments=[[int(s0), int(e0)]],
            )

    highlights.sort(key=lambda h: (-h["score"], h["start_tick"]))
    seen: dict[str, int] = {}
    for i, h in enumerate(highlights, 1):
        h["rank"] = i
        hid = h["id"]
        if hid in seen:
            seen[hid] += 1
            h["id"] = f"{hid}_{seen[hid]}"
        else:
            seen[hid] = 0

    return {
        "meta": {
            "demo": str(demo_path),
            "map": header.get("map_name", "?"),
            "server": header.get("server_name", ""),
            "tickrate": TICKRATE,
            "rounds": len(rounds),
            "knife_round": bool(knife_rounds),
            "score": score,
            "total_kills": sum(len(v) for v in deaths_by_round.values()),
            "rules": {
                "pre": PRE_TICKS / TICKRATE, "post": POST_TICKS / TICKRATE,
                "cut_gap": CUT_GAP_TICKS / TICKRATE, "cut_after": CUT_AFTER_TICKS / TICKRATE,
                "cut_before": CUT_BEFORE_TICKS / TICKRATE,
            },
            "players": [
                {"steamid": s, "name": players[s], "team": team_by_round.get(0, {}).get(s, fallback_team.get(s, ""))}
                for s in players
            ],
        },
        "highlights": highlights,
    }


def filter_highlights(analysis: dict, player_sids: list[str] | set[str], categories: list[str] | set[str]) -> list[dict]:
    """Отобрать хайлайты под выбранных игроков и включённые категории (reasons ∩ categories)."""
    ps = set(player_sids)
    cs = set(categories)
    out = [
        h for h in analysis["highlights"]
        if h["steamid"] in ps and (set(h.get("reasons", [h["category"]])) & cs)
    ]
    out.sort(key=lambda h: (-h["score"], h["start_tick"]))
    return out
