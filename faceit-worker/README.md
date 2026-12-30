# hltc-faceit — прокси FACEIT Data API + Steam для HAYLAYTCS

Cloudflare Worker `hltc-faceit` → `https://hltc-faceit.mos10enk0.workers.dev`

Умеет: приоритетно возвращать по SteamID64 профиль игрока с FACEIT (уровень 1–10 и Elo), а если
FACEIT недоступен — ник и аватар из Steam. API-ключ FACEIT хранится только в секрете Worker
(`FACEIT_KEY`), не в коде и не в exe. Кэш — в KV (`HLTC_KV`, биндинг `HLTC_FACEIT`).

## Эндпоинты

- `GET /players?steamids=7656119...,...` (до 20 ID, 17 цифр) →
  `{ ok, count, players: { "<sid>": { source, nickname, avatar, steam_avatar, level, elo, player_id, faceit_error } } }`
  - `source: "faceit"` — FACEIT ответил профилем (`level`, `elo`), `avatar` — FACEIT-аватар или Steam.
  - `source: "steam"` — запасной вариант: FACEIT не ответил/не нашёл (404/429/ошибка), но Steam-профиль
    по SteamID получен (`level: null`, `elo: null`).
  - `source: null` — ничего не нашли; в приложении показывается буквенный аватар.
- `GET /` и `/health` → `{ ok: true, service: "hltc-faceit", usage }`.
- CORS: `Access-Control-Allow-Origin: *` (нужно для fetch из WebView `tauri.localhost`).

## Кэш и лимиты FACEIT

- FACEIT: успех — 24 ч, «не найден» — 6 ч, ошибка — 5 мин, 429 — 45 с.
- Steam XML (`steamcommunity.com/profiles/<sid>?xml=1`): 24 ч.
- Запросы к FACEIT идут последовательно с паузой ~220–260 мс; при 429 — до 4 попыток с backoff,
  чтобы не упираться в лимит. Холодный запрос 10 игроков ≈ 5–10 с, из кэша ≈ 0.3 с.
- FACEIT App Studio: приложение `HAYLAYTCS`. Ключ создаётся в App Studio и кладётся в секрет Worker.

## Деплой

```powershell
cd faceit-worker
npx wrangler deploy
npx wrangler secret put FACEIT_KEY   # вставить ключ FACEIT из App Studio
```

Проверка:

```powershell
curl.exe "https://hltc-faceit.mos10enk0.workers.dev/players?steamids=76561199102689363"
```

- URL Worker зашит в `app/ui/app.js` (`FACEIT_WORKER`). Если указать неверный URL/токен — запросы
  вернут ошибку, карточки покажут буквы.
- Переключатель в приложении «FACEIT: аватарки и уровни» (localStorage `hltc.faceit`, по умолчанию
  включён) отключает сетевые запросы к Worker; ключи и токены в клиент не попадают.
