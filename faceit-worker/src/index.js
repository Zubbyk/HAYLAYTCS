// HAYLAYTCS — прокси к FACEIT Data API + Steam-профиль по SteamID64.
// Ключ FACEIT хранится в секрете Worker (FACEIT_KEY) и никогда не попадает в exe.
// Кэш: KV binding HLTC_KV (FACEIT 24 ч, Steam 24 ч, «не найдено» 6 ч, ошибки 5 мин).
// Запросы к FACEIT — последовательно с паузой и ретраем на 429 (лимит FACEIT на ключ).
// GET /players?steamids=7656119...,...  (до 20 ID)

const FACEIT_BASE = 'https://open.faceit.com/data/v4';
const UA = 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36';
const CORS = {
  'Access-Control-Allow-Origin': '*',
  'Access-Control-Allow-Methods': 'GET, OPTIONS',
  'Access-Control-Allow-Headers': 'Content-Type'
};
const json = (obj, status = 200, extra = {}) => new Response(JSON.stringify(obj), {
  status,
  headers: { 'Content-Type': 'application/json; charset=utf-8', ...CORS, ...extra }
});
const sleep = ms => new Promise(r => setTimeout(r, ms));

async function kvGet(env, key) {
  if (!env.HLTC_KV) return null;
  try { return await env.HLTC_KV.get(key, 'json'); } catch (e) { return null; }
}
async function kvPut(env, key, val, ttl) {
  if (!env.HLTC_KV) return;
  try { await env.HLTC_KV.put(key, JSON.stringify(val), { expirationTtl: ttl }); } catch (e) { /* ignore */ }
}

async function faceitLookup(env, sid) {
  for (let attempt = 0; attempt < 4; attempt++) {
    let r;
    try {
      r = await fetch(`${FACEIT_BASE}/players?game=cs2&game_player_id=${sid}`, {
        headers: { Authorization: `Bearer ${env.FACEIT_KEY}`, Accept: 'application/json' }
      });
    } catch (e) { return { error: 'fetch' }; }
    if (r.status === 429) {
      const ra = parseFloat(r.headers.get('Retry-After') || '');
      const base = (isFinite(ra) && ra > 0) ? Math.min(ra * 1000, 4000) : 900;
      await sleep(Math.min(6000, base * (attempt + 1)));
      continue;
    }
    if (r.status === 404) return { none: true };
    if (!r.ok) return { error: r.status };
    try {
      const d = await r.json();
      const g = (d.games && d.games.cs2) || {};
      const num = v => (typeof v === 'number' && isFinite(v)) ? v : (v != null && v !== '' && isFinite(Number(v)) ? Number(v) : null);
      return {
        player_id: d.player_id || null,
        nickname: d.nickname || null,
        avatar: d.avatar || null,
        country: d.country || null,
        level: num(g.skill_level),
        elo: num(g.faceit_elo)
      };
    } catch (e) { return { error: 'json' }; }
  }
  return { error: 429 };
}

async function getFaceit(env, sid) {
  const key = 'f2:' + sid;
  const cached = await kvGet(env, key);
  if (cached) return [cached, true];
  const rec = await faceitLookup(env, sid);
  await kvPut(env, key, rec, rec.error ? (rec.error === 429 ? 45 : 300) : rec.none ? 21600 : 86400);
  return [rec, false];
}

async function getSteam(env, sid) {
  const key = 's2:' + sid;
  const cached = await kvGet(env, key);
  if (cached) return [cached, true];
  let rec;
  try {
    const r = await fetch(`https://steamcommunity.com/profiles/${sid}?xml=1&l=english`, {
      headers: { 'User-Agent': UA, 'Accept-Language': 'en' },
      cf: { cacheTtl: 3600, cacheEverything: true }
    });
    if (!r.ok) rec = { error: r.status };
    else {
      const xml = await r.text();
      const pick = tag => {
        const m = xml.match(new RegExp(`<${tag}><!\\[CDATA\\[([\\s\\S]*?)\\]\\]></${tag}>`));
        return m ? m[1].trim() : null;
      };
      const avatar = pick('avatarFull') || pick('avatarMedium');
      const medium = pick('avatarMedium');
      const nickname = pick('steamID');
      rec = avatar ? { nickname, avatar, medium } : { none: true };
    }
  } catch (e) { rec = { error: 'fetch' }; }
  await kvPut(env, key, rec, rec.error ? 300 : rec.none ? 21600 : 86400);
  return [rec, false];
}

async function resolve(env, sid) {
  const [f, faceitCached] = await getFaceit(env, sid);
  if (!faceitCached && !(f && (f.none || f.error))) await sleep(220);
  const [s] = await getSteam(env, sid);
  const steamOk = !!(s && !s.error && !s.none && s.avatar);
  const faceitOk = !!(f && !f.error && !f.none);
  const steamAvatar = steamOk ? s.avatar : null;
  return {
    freshFaceit: !faceitCached,
    player: {
      ok: true,
      source: faceitOk ? 'faceit' : (steamOk ? 'steam' : null),
      nickname: faceitOk ? (f.nickname || null) : (steamOk ? s.nickname : null),
      avatar: faceitOk ? (f.avatar || steamAvatar) : steamAvatar,
      steam_avatar: steamAvatar,
      level: faceitOk ? f.level : null,
      elo: faceitOk ? f.elo : null,
      player_id: faceitOk ? f.player_id : null,
      faceit_error: f && f.error ? f.error : (f && f.none ? 404 : null)
    }
  };
}

export default {
  async fetch(request, env) {
    const url = new URL(request.url);
    if (request.method === 'OPTIONS') return new Response(null, { status: 204, headers: CORS });
    if (request.method !== 'GET') return json({ ok: false, error: 'method not allowed' }, 405);
    if (url.pathname === '/' || url.pathname === '/health') {
      return json({ ok: true, service: 'hltc-faceit', usage: '/players?steamids=7656119...,...' });
    }
    if (url.pathname === '/players' || url.pathname === '/player') {
      if (!env.FACEIT_KEY) return json({ ok: false, error: 'FACEIT_KEY secret is not set' }, 500);
      const raw = url.searchParams.get('steamids') || url.searchParams.get('steamid') || '';
      const ids = [...new Set(raw.split(',').map(x => x.trim()).filter(x => /^\d{17}$/.test(x)))].slice(0, 20);
      if (!ids.length) return json({ ok: false, error: 'no valid steamids (17 digits)' }, 400);
      const players = {};
      let fresh = 0;
      for (const id of ids) {
        const r = await resolve(env, id);
        players[id] = r.player;
        if (r.freshFaceit) { fresh++; if (fresh > 1) await sleep(260); }
      }
      return json({ ok: true, count: ids.length, players }, 200, { 'Cache-Control': 'public, max-age=300' });
    }
    return json({ ok: false, error: 'not found' }, 404);
  }
};
