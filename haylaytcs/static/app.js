(() => {
  'use strict';
  const $ = id => document.getElementById(id);
  const esc = s => String(s ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));

  const KIND_RU = { 'ACE': 'ACE', '4K': '4K', '3K': '3K', '2K': '2K', 'CLUTCH': 'КЛАТЧ', 'DEFUSE': 'ДЕФЬЮЗ', 'OPENING': 'ПЕРВЫЙ КИЛ', 'WINNING': 'ПОБЕДНЫЙ КИЛ', 'KNIFE': 'НОЖ', 'AWP': 'AWP', 'FUNNY': 'СМЕШНАЯ СМЕРТЬ' };
  const TAG_RU = {
    'ROUND-WINNING KILL': 'победный кил', 'ALL HEADSHOTS': 'все в голову', 'OPENING KILL': 'первый кил', 'DEFUSE': 'дефьюз',
    'WALLBANG': 'прострел', 'THROUGH SMOKE': 'через дым', 'NO-SCOPE': 'ноускоуп', 'BLINDED': 'ослеплён', 'KNIFE': 'нож',
    'PLANTED': 'бомба', 'ZEUS': 'зевс', 'AWP': 'AWP', 'IN-AIR': 'в прыжке', 'SELF-KILL': 'сам себя', 'TEAMKILL': 'тиммкил',
    'GRENADE': 'граната', 'FUNNY DEATH': 'смешная смерть'
  };
  const STAGE_RU = { prepare: 'Подготовка', record: 'Запись POV · CS2 + HLAE', encode: 'Кодирование', report: 'Отчёт и библиотека', done: 'Готово', error: 'Ошибка' };

  const tagRu = t => t.startsWith('CLUTCH') ? 'клатч ' + t.slice(7) : (TAG_RU[t] || t);
  const pluralWord = (n, one, few, many) => { const a = Math.abs(n) % 100, b = a % 10; return a > 10 && a < 20 ? many : b === 1 ? one : b >= 2 && b <= 4 ? few : many; };
  const plural = (n, one, few, many) => n + ' ' + pluralWord(n, one, few, many);
  const fmtDur = sec => { sec = Math.max(0, Math.round(sec)); const m = Math.floor(sec / 60), s = sec % 60; return m + ':' + String(s).padStart(2, '0'); };
  const fmtClock = sec => { sec = Math.max(0, Math.round(sec)); const m = Math.floor(sec / 60), s = sec % 60; return String(m).padStart(2, '0') + ':' + String(s).padStart(2, '0'); };
  const fmtMB = mb => mb >= 1024 ? (mb / 1024).toFixed(2).replace('.', ',') + ' ГБ' : (Math.round(mb * 10) / 10) + ' МБ';

  const S = {
    status: null, view: 'cut', step: 'drop', upload: null, info: null,
    selectedPlayers: new Set(), selectedCats: new Set(), quality: 'hevc26',
    job: null, pollTimer: null, library: [],
  };

  /* ---------------- helpers ---------------- */
  function toast(msg, isErr) {
    const t = $('toast'); t.textContent = msg; t.classList.toggle('err', !!isErr); t.classList.add('on');
    clearTimeout(toast._t); toast._t = setTimeout(() => t.classList.remove('on'), isErr ? 3600 : 2200);
  }
  async function api(path, opts) {
    const r = await fetch(path, opts || {});
    let data = null;
    try { data = await r.json(); } catch (e) { /* ignore */ }
    if (!r.ok || (data && data.ok === false)) throw new Error((data && data.error) || ('Ошибка сервера (' + r.status + ')'));
    return data;
  }
  const postJSON = obj => ({ method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(obj) });

  function showStep(step) {
    S.step = step;
    const map = { drop: 'stepDrop', busy: 'stepBusy', setup: 'stepSetup', progress: 'stepProgress', done: 'stepDone' };
    Object.entries(map).forEach(([k, id]) => { $(id).hidden = k !== step; });
    window.scrollTo({ top: 0, behavior: 'instant' in window ? 'instant' : 'auto' });
  }
  function showView(view) {
    S.view = view;
    document.querySelectorAll('.tab').forEach(t => t.classList.toggle('on', t.dataset.view === view));
    $('view-cut').hidden = view !== 'cut';
    $('view-library').hidden = view !== 'library';
    if (view === 'library') loadLibrary();
    window.scrollTo({ top: 0 });
  }

  /* ---------------- boot ---------------- */
  async function boot() {
    try {
      const st = await api('/api/status');
      S.status = st;
      $('footVer').textContent = 'v' + st.version;
      $('footOut').textContent = 'Клипы: ' + st.out_dir;
      $('outDir').textContent = st.out_dir;
      $('qualitySel').innerHTML = st.qualities.map(q => `<option value="${esc(q.key)}">${esc(q.label)}</option>`).join('');
      S.quality = st.default_quality || 'hevc26';
      $('qualitySel').value = S.quality;
      $('qualitySel').addEventListener('change', e => { S.quality = e.target.value; });
      loadLibrary();
      if (st.job_running) {
        const r = await api('/api/job');
        if (r.job && r.job.state === 'running') {
          S.job = r.job; showView('cut'); showStep('progress'); renderProgress(S.job); pollJob();
        }
      }
    } catch (e) {
      toast('Не получилось связаться с панелью: ' + e.message, true);
    }
  }

  /* ---------------- step 1: upload ---------------- */
  const dz = $('dropzone');
  dz.addEventListener('click', () => $('fileInput').click());
  dz.addEventListener('keydown', e => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); $('fileInput').click(); } });
  $('fileInput').addEventListener('change', e => { const f = e.target.files && e.target.files[0]; if (f) uploadFile(f); });
  ['dragenter', 'dragover'].forEach(ev => dz.addEventListener(ev, e => { e.preventDefault(); e.stopPropagation(); dz.classList.add('over'); }));
  ['dragleave', 'dragend'].forEach(ev => dz.addEventListener(ev, e => { e.preventDefault(); dz.classList.remove('over'); }));
  dz.addEventListener('drop', e => {
    e.preventDefault(); e.stopPropagation(); dz.classList.remove('over');
    const f = e.dataTransfer && e.dataTransfer.files && e.dataTransfer.files[0];
    if (f) uploadFile(f);
  });
  window.addEventListener('dragover', e => e.preventDefault());
  window.addEventListener('drop', e => e.preventDefault());

  function uploadFile(file) {
    const nm = (file.name || '').toLowerCase();
    if (!/\.(dem|zst|gz|bz2)$/.test(nm)) { toast('Нужен файл демки: .dem, .dem.zst, .dem.gz или .dem.bz2', true); return; }
    showStep('busy');
    $('busyTitle').textContent = 'Загружаю демку…';
    $('busySub').textContent = file.name + ' · ' + fmtMB(file.size / 1048576);
    $('busySpin').hidden = false; $('busyBarWrap').hidden = false;
    $('busyBar').style.width = '0%'; $('busyLabel').textContent = '0%';
    const xhr = new XMLHttpRequest();
    xhr.open('POST', '/api/upload');
    xhr.setRequestHeader('X-Filename', encodeURIComponent(file.name));
    xhr.upload.onprogress = e => {
      if (!e.lengthComputable) return;
      const p = Math.round(e.loaded / e.total * 100);
      $('busyBar').style.width = p + '%';
      $('busyLabel').textContent = p + '% · ' + (e.loaded / 1048576).toFixed(0) + ' из ' + (e.total / 1048576).toFixed(0) + ' МБ';
    };
    xhr.onerror = () => failUpload('Не получилось отправить файл — панель ещё запущена?');
    xhr.onload = () => {
      let data = null;
      try { data = JSON.parse(xhr.responseText); } catch (e) { /* ignore */ }
      if (xhr.status !== 200 || !data || !data.ok) { failUpload((data && data.error) || ('Ошибка загрузки (' + xhr.status + ')')); return; }
      S.upload = { id: data.upload_id, name: data.name, size_mb: data.size_mb };
      analyzeDemo();
    };
    xhr.send(file);
  }
  function failUpload(msg) {
    showStep('drop');
    $('fileInput').value = '';
    toast(msg, true);
  }
  async function analyzeDemo() {
    $('busyTitle').textContent = 'Анализирую демку…';
    $('busySub').textContent = 'Распаковываю и ищу моменты: мультикилы, клатчи, победные килы, AWP, смешные смерти…';
    $('busySpin').hidden = false; $('busyBarWrap').hidden = true;
    $('busyLabel').textContent = 'Обычно 2–5 секунд';
    try {
      const info = await api('/api/analyze', postJSON({ upload_id: S.upload.id }));
      S.info = info;
      S.selectedPlayers = new Set();
      S.selectedCats = new Set(S.status.default_categories || []);
      S.quality = S.status.default_quality || 'hevc26';
      $('qualitySel').value = S.quality;
      showStep('setup');
      renderSetup();
    } catch (e) {
      failUpload(e.message);
    }
  }

  /* ---------------- step 2: setup ---------------- */
  function filterHighlights() {
    if (!S.info) return [];
    const pls = S.selectedPlayers, cats = S.selectedCats;
    return S.info.highlights
      .filter(h => pls.has(h.steamid) && (h.reasons || [h.category]).some(r => cats.has(r)))
      .sort((a, b) => b.score - a.score || a.start_tick - b.start_tick);
  }
  function allCountsByPlayer() {
    const m = {};
    S.info.highlights.forEach(h => { m[h.steamid] = (m[h.steamid] || 0) + 1; });
    return m;
  }

  function renderSetup() {
    const info = S.info, meta = info.meta, me = info.me || S.status.me;
    const score = meta.score || {};
    $('demoCard').innerHTML =
      `<div><div class="dc-map">${esc(meta.map)}</div></div>` +
      `<div class="dc-info"><b>${esc((meta.server || '').replace('register to play here', '').trim() || 'CS2 демка')}</b>` +
      `<span>${plural(meta.rounds, 'раунд', 'раунда', 'раундов')}${meta.knife_round ? ' (включая ножевой)' : ''} · счёт CT ${score.CT || 0} : ${score.T || 0} T · ${meta.total_kills || 0} килов</span>` +
      `<span>Демка: ${esc(info.name)} · разбор ${meta.parse_seconds || '?'} с</span></div>` +
      `<div class="dc-stats"><div class="dc-stat"><b>${info.highlights.length}</b><span>моментов</span></div><div class="dc-stat"><b>${meta.players.length}</b><span>игроков</span></div></div>`;
    renderPlayers(); renderCats(); refreshSelection();
  }

  function renderPlayers() {
    const info = S.info, me = info.me || S.status.me;
    const counts = allCountsByPlayer();
    const players = [...info.meta.players].sort((a, b) => {
      const am = a.steamid === me.steamid, bm = b.steamid === me.steamid;
      if (am !== bm) return am ? -1 : 1;
      return (counts[b.steamid] || 0) - (counts[a.steamid] || 0) || a.name.localeCompare(b.name);
    });
    $('playersGrid').innerHTML = players.map(p => {
      const c = counts[p.steamid] || 0;
      const isMe = p.steamid === me.steamid;
      const on = S.selectedPlayers.has(p.steamid);
      return `<label class="pcheck${on ? ' on' : ''}${c === 0 ? ' disabled' : ''}" data-sid="${esc(p.steamid)}">` +
        `<input type="checkbox" ${on ? 'checked' : ''} ${c === 0 ? 'disabled' : ''}>` +
        `<span class="pbox"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3.4" stroke-linecap="round" stroke-linejoin="round"><path d="m5 12.5 4.5 4.5L19 7.5"/></svg></span>` +
        `<span class="pname">${esc(p.name)}</span>${isMe ? '<span class="pbadge">ты</span>' : ''}<span class="pcount">${c}</span></label>`;
    }).join('');
    $('playersGrid').querySelectorAll('.pcheck').forEach(el => {
      const cb = el.querySelector('input');
      cb.addEventListener('change', () => {
        const sid = el.dataset.sid;
        if (cb.checked) S.selectedPlayers.add(sid); else S.selectedPlayers.delete(sid);
        el.classList.toggle('on', cb.checked);
        refreshSelection();
      });
    });
  }

  function renderCats() {
    const cats = S.status.categories || [];
    const counts = allCountsByPlayer();
    $('catsGrid').innerHTML = cats.map(c => {
      const on = S.selectedCats.has(c.key);
      return `<label class="ccheck${on ? ' on' : ''}" data-key="${esc(c.key)}">` +
        `<input type="checkbox" ${on ? 'checked' : ''}>` +
        `<span class="pbox"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3.4" stroke-linecap="round" stroke-linejoin="round"><path d="m5 12.5 4.5 4.5L19 7.5"/></svg></span>` +
        `<span class="ctext"><b>${esc(c.label)} <span class="ccount" id="ccount-${esc(c.key)}">0</span></b><small>${esc(c.hint)}</small></span></label>`;
    }).join('');
    $('catsGrid').querySelectorAll('.ccheck').forEach(el => {
      const cb = el.querySelector('input');
      cb.addEventListener('change', () => {
        const key = el.dataset.key;
        if (cb.checked) S.selectedCats.add(key); else S.selectedCats.delete(key);
        el.classList.toggle('on', cb.checked);
        refreshSelection();
      });
    });
  }

  function estimateSeconds(list) {
    let rec = 0, enc = 0;
    const pls = new Set();
    list.forEach(h => {
      pls.add(h.steamid);
      (h.segments || [[h.start_tick, h.end_tick]]).forEach(([s, e]) => { rec += (e - s) / 64; });
      enc += h.duration * 0.8;
    });
    return rec + enc + pls.size * 17 + list.length * 2.2;
  }

  function refreshSelection() {
    const list = filterHighlights();
    const pls = S.selectedPlayers;
    // счётчики категорий (по выбранным игрокам)
    (S.status.categories || []).forEach(c => {
      const el = $('ccount-' + c.key);
      if (!el) return;
      const n = S.info.highlights.filter(h => pls.has(h.steamid) && (h.reasons || [h.category]).includes(c.key)).length;
      el.textContent = n;
      el.classList.toggle('zero', n === 0);
    });
    const dur = list.reduce((a, h) => a + h.duration, 0);
    const eta = estimateSeconds(list);
    $('sumClips').textContent = list.length;
    $('sumDur').textContent = fmtDur(dur);
    if (!list.length) $('sumEta').textContent = '—';
    else $('sumEta').textContent = eta >= 90 ? '≈ ' + Math.round(eta / 60) + ' мин' : '≈ ' + Math.round(eta) + ' с';
    const names = S.info.meta.players.filter(p => pls.has(p.steamid)).map(p => p.name);
    $('sumPlayers').textContent = names.length ? names.join(', ') : '—';
    $('sumPlayers').title = names.join(', ');
    const btn = $('btnStart');
    if (!pls.size) { btn.disabled = true; btn.textContent = 'Выбери игроков'; }
    else if (!list.length) { btn.disabled = true; btn.textContent = 'Нет моментов — включи типы'; }
    else { btn.disabled = false; btn.textContent = 'Нарезать ' + plural(list.length, 'клип', 'клипа', 'клипов'); }
    // превью
    $('previewCnt').textContent = list.length;
    $('previewList').innerHTML = list.map((h, i) => {
      const kcls = h.kind === 'FUNNY' ? ' funny' : h.kind === 'DEFUSE' ? ' defuse' : '';
      const tags = (h.tags || []).filter(t => t !== 'FUNNY DEATH').map(tagRu).join(' · ');
      const cut = h.cut_seconds > 0.05 ? `<span class="cut">склейка −${h.cut_seconds.toFixed(1)} с</span>` : '';
      return `<div class="prow"><span class="k${kcls}">${esc(KIND_RU[h.kind] || h.kind)}</span><span class="who">${esc(h.player)}</span>` +
        `<span class="meta">Раунд ${h.round}${tags ? ' · ' + esc(tags) : ''}</span>${cut}<span class="dur">${h.duration.toFixed(1)} с</span></div>`;
    }).join('') || '<div class="prow" style="color:var(--dim)">Ничего не выбрано</div>';
  }

  $('pickMe').addEventListener('click', () => {
    const me = S.info.me || S.status.me;
    const counts = allCountsByPlayer();
    S.selectedPlayers = new Set(counts[me.steamid] ? [me.steamid] : []);
    renderPlayers(); refreshSelection();
  });
  $('pickAll').addEventListener('click', () => {
    const counts = allCountsByPlayer();
    S.selectedPlayers = new Set(Object.keys(counts).filter(s => counts[s] > 0));
    renderPlayers(); refreshSelection();
  });
  $('pickNone').addEventListener('click', () => {
    S.selectedPlayers = new Set(); renderPlayers(); refreshSelection();
  });
  $('btnReset').addEventListener('click', resetAll);
  $('btnOpenOut').addEventListener('click', () => api('/api/open-folder', postJSON({})).catch(e => toast(e.message, true)));

  $('btnStart').addEventListener('click', async () => {
    const list = filterHighlights();
    if (!list.length) return;
    const players = [...S.selectedPlayers];
    const categories = [...S.selectedCats];
    $('btnStart').disabled = true;
    try {
      const r = await api('/api/start', postJSON({ upload_id: S.upload.id, players, categories, quality: S.quality }));
      S.job = { state: 'running', frac: 0, stage: 'prepare', message: 'Готовлю нарезку…', log: [], done_clips: [], results: [], total_clips: r.total_clips, started: Date.now() / 1000, slug: S.info.slug };
      showStep('progress'); renderProgress(S.job); pollJob();
    } catch (e) {
      $('btnStart').disabled = false;
      toast(e.message, true);
    }
  });

  /* ---------------- step 3: progress ---------------- */
  function stopPolling() { if (S.pollTimer) { clearTimeout(S.pollTimer); S.pollTimer = null; } }
  function pollJob() {
    stopPolling();
    S.pollTimer = setTimeout(async () => {
      try {
        const r = await api('/api/job');
        const job = r.job;
        if (job) {
          S.job = job;
          if (S.step === 'progress' || job.state === 'running') renderProgress(job);
          if (job.state === 'done') {
            if (S.step === 'progress') { renderDone(job); }
            loadLibrary();
            return;
          }
          if (job.state === 'error') {
            const b = $('btnStart'); if (b) b.disabled = false;
            return;
          }
        }
      } catch (e) { /* панель могла закрыться — просто пробуем ещё раз */ }
      if (S.job && S.job.state === 'running') pollJob();
    }, 800);
  }

  function renderProgress(job) {
    const running = job.state === 'running';
    let pct = Math.floor((job.frac || 0) * 100);
    if (running) pct = Math.min(99, pct);
    if (job.state === 'error') pct = Math.min(99, pct);
    $('progPct').textContent = pct + '%';
    $('progBar').style.width = pct + '%';
    $('progStage').textContent = STAGE_RU[job.stage] || job.stage || '';
    $('progMsg').textContent = job.message || '';
    const now = job.finished || Date.now() / 1000;
    $('progTime').textContent = fmtClock(now - (job.started || now));
    const done = job.done_clips || [];
    $('progDoneCnt').textContent = done.length + ' / ' + (job.total_clips || 0);
    $('progDoneList').innerHTML = done.length
      ? done.map(d => `<div class="done-item"><i>✓</i>${esc(d)}</div>`).join('')
      : '<div class="done-item" style="color:var(--dim)">Первый клип появится после записи и кодирования</div>';
    const log = (job.log || []).slice(-40).reverse().slice(0, 12);
    $('progLog').innerHTML = log.map(l => `<div><b>${Number(l.t).toFixed(1)}с</b>${esc(l.msg)}</div>`).join('') || '<div>…</div>';
    const errBox = $('progError');
    if (job.state === 'error') {
      errBox.hidden = false;
      $('progErrorText').textContent = 'Ошибка: ' + (job.error || 'неизвестная') + '. Чаще всего это значит, что CS2 или FACEIT Anti-Cheat были открыты — закрой их и попробуй снова.';
    } else {
      errBox.hidden = true;
    }
  }
  $('btnRetry').addEventListener('click', () => {
    stopPolling();
    if (S.job && S.job.state === 'running') { toast('Нарезка ещё идёт', true); return; }
    S.job = null;
    showStep('setup');
    if (S.info) { renderSetup(); }
  });

  /* ---------------- step 4: done ---------------- */
  function renderDone(job) {
    stopPolling();
    const ok = (job.results || []).filter(r => r.status !== 'error' && r.file);
    const bad = (job.results || []).filter(r => r.status === 'error' || !r.file);
    const totalMB = ok.reduce((a, r) => a + (r.size_mb || 0), 0);
    const elapsed = (job.finished || Date.now() / 1000) - (job.started || Date.now() / 1000);
    $('doneTitle').textContent = 'Готово! ' + plural(ok.length, 'клип', 'клипа', 'клипов');
    $('doneSub').textContent = (job.match && job.match.map ? job.match.map + ' · ' : '') + fmtMB(totalMB) + ' · заняло ' + fmtClock(elapsed) +
      (bad.length ? ' · не вышло: ' + bad.length : '') + ' · папка ' + (S.status ? S.status.out_dir : '') + '\\' + job.slug;
    $('doneReport').href = '/view/' + encodeURIComponent(job.slug) + '/index.html';
    $('doneFolder').onclick = () => api('/api/open-folder', postJSON({ slug: job.slug })).catch(e => toast(e.message, true));
    $('doneLibrary').onclick = () => { resetAll(); showView('library'); };
    $('doneAgain').onclick = () => { resetAll(); };
    $('doneClips').innerHTML = ok.map(r => {
      const kcls = r.kind === 'FUNNY' ? ' funny' : r.kind === 'DEFUSE' ? ' defuse' : '';
      const src = '/view/' + encodeURIComponent(job.slug) + '/clips/' + encodeURIComponent(r.file);
      return `<div class="clip-card">` +
        `<video src="${src}" controls preload="metadata" playsinline></video>` +
        `<div class="clip-meta"><div class="cm-top"><span class="clip-kind${kcls}">${esc(KIND_RU[r.kind] || r.kind)}</span><span class="who">${esc(r.player)}</span><span class="sub">раунд ${r.round}</span></div>` +
        `<div class="sub">${r.duration ? Number(r.duration).toFixed(1) : '?'} с · ${fmtMB(r.size_mb || 0)}${r.cut_seconds > 0.05 ? ' · склейка −' + Number(r.cut_seconds).toFixed(1) + ' с' : ''}${r.status === 'warn' ? ' · длина чуть отличается от ожидаемой' : ''}</div></div></div>`;
    }).join('') || '<div class="empty"><b>Клипы не получились</b>Попробуй ещё раз — проверь, что CS2 и FACEIT AC закрыты.</div>';
    showStep('done');
    toast('Нарезка готова: ' + ok.length + ' ' + pluralWord(ok.length, 'клип', 'клипа', 'клипов'));
  }

  function resetAll() {
    stopPolling();
    S.upload = null; S.info = null; S.job = null;
    S.selectedPlayers = new Set(); S.selectedCats = new Set();
    $('fileInput').value = '';
    $('doneClips').innerHTML = '';
    showStep('drop');
  }

  /* ---------------- library ---------------- */
  async function loadLibrary() {
    try {
      const r = await api('/api/library');
      S.library = r.matches || [];
      const cnt = S.library.length;
      $('libCount').hidden = cnt === 0; $('libCount').textContent = cnt;
      renderLibrary();
    } catch (e) { /* ignore */ }
  }
  function renderLibrary() {
    const outDir = S.status ? S.status.out_dir : 'E:\\Highlights';
    $('libSub').textContent = 'Клипы хранятся локально в ' + outDir + (S.library.length ? ' · матчей: ' + S.library.length : '');
    $('libEmpty').hidden = S.library.length > 0;
    $('libGrid').innerHTML = S.library.map(m => {
      const date = (m.added_at || '').replace('T', ' ').slice(0, 16);
      const players = (m.players || []).map(p => `<span class="lib-pl">${esc(p.name)}</span>`).join('');
      return `<div class="lib-card" data-slug="${esc(m.slug)}">` +
        `<div class="lib-top"><div style="min-width:0"><div class="lib-map">${esc(m.map)}</div><div class="lib-demo">${esc(m.demo_name || '')}</div></div><div class="lib-date mono">${esc(date)}</div></div>` +
        `<div class="lib-players">${players}</div>` +
        `<div class="lib-stats"><span><b>${m.clips_count}</b> ${pluralWord(m.clips_count, 'клип', 'клипа', 'клипов')}</span><span><b>${fmtMB(m.total_mb || 0)}</b></span><span>CT <b>${(m.score && m.score.CT) || 0}</b> : <b>${(m.score && m.score.T) || 0}</b> T</span></div>` +
        `<div class="lib-actions"><a class="btn-primary" style="padding:8px 13px;font-size:12.5px" href="/view/${encodeURIComponent(m.slug)}/index.html" target="_blank" rel="noopener">Смотреть отчёт</a>` +
        `<button class="mini" data-act="folder" type="button">Папка</button><button class="mini danger" data-act="delete" type="button">Удалить</button></div></div>`;
    }).join('');
  }
  $('libGrid').addEventListener('click', async e => {
    const btn = e.target.closest('[data-act]');
    if (!btn) return;
    const slug = btn.closest('.lib-card').dataset.slug;
    const m = S.library.find(x => x.slug === slug);
    if (btn.dataset.act === 'folder') {
      try { await api('/api/open-folder', postJSON({ slug })); } catch (err) { toast(err.message, true); }
    } else if (btn.dataset.act === 'delete') {
      if (!confirm('Удалить нарезку ' + (m ? m.map + ' (' + m.clips_count + ' клипов)' : slug) + '? Видео и отчёт будут удалены с диска.')) return;
      try { await api('/api/library/delete', postJSON({ slug })); toast('Удалено'); loadLibrary(); } catch (err) { toast(err.message, true); }
    }
  });
  $('libOpenFolder').addEventListener('click', () => api('/api/open-folder', postJSON({})).catch(e => toast(e.message, true)));

  /* ---------------- nav / quit ---------------- */
  document.querySelectorAll('.tab').forEach(t => t.addEventListener('click', () => showView(t.dataset.view)));
  $('btnQuit').addEventListener('click', async () => {
    if (S.job && S.job.state === 'running') { toast('Идёт нарезка — сначала дождись окончания', true); return; }
    if (!confirm('Закрыть HAYLAYTCS? Панель выключится, открыть снова — ярлыком на рабочем столе.')) return;
    try { await api('/api/shutdown', postJSON({})); } catch (e) { /* ignore */ }
    const ov = document.createElement('div');
    ov.className = 'overlay-closed';
    ov.innerHTML = '<div><b>HAYLAYTCS закрыт</b><span>Можно закрыть эту вкладку. Запустить снова — ярлык «HAYLAYTCS» на рабочем столе.</span></div>';
    document.body.appendChild(ov);
  });

  boot();
})();
