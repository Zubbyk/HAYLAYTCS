"""Запуск панели HAYLAYTCS без окна консоли (для ярлыка на рабочем столе)."""

import pathlib
import sys

ROOT = pathlib.Path(__file__).resolve().parent
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

try:
    from haylaytcs.web import serve

    serve(open_browser=True)
except Exception:  # noqa: BLE001
    import traceback

    try:
        (ROOT / "work").mkdir(exist_ok=True)
        (ROOT / "work" / "panel_error.log").write_text(traceback.format_exc(), encoding="utf-8")
    except Exception:
        pass
