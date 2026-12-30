"""Русские подписи для типов и тегов хайлайтов (используются в консоли)."""

KIND_RU = {
    "ACE": "ACE",
    "4K": "4K",
    "3K": "3K",
    "2K": "2K",
    "CLUTCH": "КЛАТЧ",
    "DEFUSE": "ДЕФЬЮЗ",
    "OPENING": "ПЕРВЫЙ КИЛ",
    "WINNING": "ПОБЕДНЫЙ КИЛ",
}

TAG_RU = {
    "ROUND-WINNING KILL": "победный кил",
    "ALL HEADSHOTS": "все в голову",
    "OPENING KILL": "первый кил раунда",
    "DEFUSE": "дефьюз",
    "WALLBANG": "прострел",
    "THROUGH SMOKE": "через дым",
    "NO-SCOPE": "ноускоуп",
    "BLINDED": "ослеплён",
    "KNIFE": "нож",
    "KNIFE ROUND": "ножевой раунд",
    "PLANTED": "бомба заложена",
    "ZEUS": "зевс",
    "AWP": "AWP",
}


def tag_ru(tag: str) -> str:
    if tag.startswith("CLUTCH"):
        return "клатч " + tag[len("CLUTCH"):].strip()
    return TAG_RU.get(tag, tag)
