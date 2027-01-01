(() => {
  'use strict';
  const TAURI = window.__TAURI__;
  const invoke = (cmd, args) => TAURI.core.invoke(cmd, args || {});
  const $ = id => document.getElementById(id);
  const esc = s => String(s ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));

  const KIND_RU = { 'ACE': 'ACE', '4K': '4K', '3K': '3K', '2K': '2K', 'CLUTCH': 'КЛАТЧ', 'DEFUSE': 'ДЕФЬЮЗ', 'OPENING': 'ПЕРВЫЙ КИЛ', 'WINNING': 'ПОБЕДНЫЙ КИЛ', 'KNIFE': 'НОЖ', 'AWP': 'AWP', 'FUNNY': 'СМЕШНАЯ СМЕРТЬ', 'GRENADE': 'ГРЕНАДА' };
  const TAG_RU = {
    'ROUND-WINNING KILL': 'победный кил', 'ALL HEADSHOTS': 'все в голову', 'OPENING KILL': 'первый кил', 'DEFUSE': 'дефьюз',
    'WALLBANG': 'прострел', 'THROUGH SMOKE': 'через дым', 'NO-SCOPE': 'ноускоуп', 'BLINDED': 'ослеплён', 'KNIFE': 'нож',
    'PLANTED': 'бомба', 'ZEUS': 'зевс', 'AWP': 'AWP', 'IN-AIR': 'в прыжке', 'SELF-KILL': 'сам себя', 'TEAMKILL': 'тиммкил',
    'GRENADE': 'граната', 'FUNNY DEATH': 'смешная смерть'
  };
  const STAGE_RU = { prepare: 'Подготовка', record: 'Запись POV · CS2 + HLAE', encode: 'Кодирование', report: 'Библиотека', done: 'Готово', error: 'Ошибка' };
  const BUSY_STAGES = ['Распаковываю демку…', 'Читаю раунды и килы…', 'Считаю клатчи и мультикилы…', 'Ищу гранаты и смешные смерти…', 'Собираю карточки игроков…'];
  const CONFETTI_COLORS = ['#c9ff2f', '#2be7ff', '#ff5c5c', '#ffb62e', '#ffffff'];
  const FACEIT_WORKER = 'https://hltc-faceit.mos10enk0.workers.dev';
  // Официальная палитра значков FACEIT (как в Rust killfeed::level_rgb):
  // 1 — серый, 2–3 — зелёный, 4–7 — жёлтый, 8–9 — оранжевый, 10 — красный.
  const LVL_COLORS = { 1: '#dddddd', 2: '#47e36e', 3: '#47e36e', 4: '#ffcd25', 5: '#ffcd25', 6: '#ffcd25', 7: '#ffcd25', 8: '#ff6c20', 9: '#ff6c20', 10: '#e80128' };
  const LVL_TEXT = { 10: '#ffffff' };
  const lvlStyle = l => `--lc:${LVL_COLORS[l] || '#555'};` + (LVL_TEXT[l] ? `color:${LVL_TEXT[l]};` : '');
  const ICON_STAR = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round"><path d="m12 3 2.7 5.7 6.3.8-4.6 4.3 1.2 6.2L12 17l-5.6 3 1.2-6.2L3 9.5l6.3-.8L12 3Z"/></svg>';
  const ICON_FOLDER = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M3 7.5A2.5 2.5 0 0 1 5.5 5H9l2 2.5h7.5A2.5 2.5 0 0 1 21 10v7.5A2.5 2.5 0 0 1 18.5 20h-13A2.5 2.5 0 0 1 3 17.5v-10Z"/></svg>';
  const ICON_TRASH = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M4 7h16"/><path d="M9 7V4h6v3"/><path d="M6.5 7l.8 12a1 1 0 0 0 1 1h7.4a1 1 0 0 0 1-1l.8-12"/></svg>';
  const ICON_EXPAND = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M8 3H3v5M16 3h5v5M21 16v5h-5M3 16v5h5"/></svg>';
  const ICON_PLAY = '<svg viewBox="0 0 24 24" class="ic-play"><path d="M8 5.2v13.6L19 12 8 5.2Z"/></svg>';
  const ICON_PAUSE = '<svg viewBox="0 0 24 24" class="ic-play"><path d="M7 5h3.6v14H7zM13.4 5H17v14h-3.6z"/></svg>';
  const ICON_REPLAY = '<svg viewBox="0 0 24 24" class="ic-line"><path d="M4 12a8 8 0 1 0 2.4-5.7"/><path d="M4 4v5h5"/></svg>';
  const ICON_VOL = '<svg viewBox="0 0 24 24" class="ic-line"><path d="M4 9v6h4l5 4V5L8 9H4Z"/><path d="M16 9.2a4 4 0 0 1 0 5.6M18.4 6.7a7.5 7.5 0 0 1 0 10.6"/></svg>';
  const ICON_MUTE = '<svg viewBox="0 0 24 24" class="ic-line"><path d="M4 9v6h4l5 4V5L8 9H4Z"/><path d="m16.4 9.6 5 4.8m0-4.8-5 4.8"/></svg>';
  const ICON_FS = '<svg viewBox="0 0 24 24" class="ic-line ic-enter"><path d="M8 3H3v5M16 3h5v5M21 16v5h-5M3 16v5h5"/></svg><svg viewBox="0 0 24 24" class="ic-line ic-exit"><path d="M3 8h5V3M21 8h-5V3M16 21v-5h5M8 21v-5H3"/></svg>';
  // Координаты POV-окон на видео 16:9 (в процентах) — точно по рамкам E · Arena Glass:
  // окна 900×506 в (12, 246) и (1008, 246) на 1920×1080, радиус 29 px (3.2222% / 5.7312%).
  // clip-path вырезает только полосу за колонкой VS (шестиугольник 902..1018 × 340..658),
  // чтобы обводка не залезала на неё и совпадала с рамкой, которая в видео тоже уходит под колонку.
  const POV_LAYOUTS = {
    arena_glass: {
      pov1: {
        left: 0.625, top: 22.7778, width: 46.875, height: 46.8519, radius: '3.2222% / 5.7312%',
        clip: 'polygon(0 0, 100% 0, 100% 22.175%, 98.8889% 22.925%, 98.8889% 77.075%, 100% 77.824%, 100% 100%, 0 100%)'
      },
      pov2: {
        left: 52.5, top: 22.7778, width: 46.875, height: 46.8519, radius: '3.2222% / 5.7312%',
        clip: 'polygon(0 0, 100% 0, 100% 100%, 0 100%, 0 77.824%, 1.1111% 77.075%, 1.1111% 22.925%, 0 22.175%)'
      }
    },
    legacy: {
      pov1: { left: 0, top: 25, width: 50, height: 50, radius: '0' },
      pov2: { left: 50, top: 25, width: 50, height: 50, radius: '0' }
    }
  };
  let activePovViewer = null;
  let playerFs = null; // активный «свой» фуллскрин плеера: { stage, player }

  const tagRu = t => t.startsWith('CLUTCH') ? 'клатч ' + t.slice(7) : (TAG_RU[t] || t);
  const pluralWord = (n, one, few, many) => { const a = Math.abs(n) % 100, b = a % 10; return a > 10 && a < 20 ? many : b === 1 ? one : b >= 2 && b <= 4 ? few : many; };
  const plural = (n, one, few, many) => n + ' ' + pluralWord(n, one, few, many);
  const fmtDur = sec => { sec = Math.max(0, Math.round(sec)); const m = Math.floor(sec / 60), s = sec % 60; return m + ':' + String(s).padStart(2, '0'); };
  const fmtClock = sec => { sec = Math.max(0, Math.round(sec)); const m = Math.floor(sec / 60), s = sec % 60; return String(m).padStart(2, '0') + ':' + String(s).padStart(2, '0'); };
  const fmtMB = mb => mb >= 1024 ? (mb / 1024).toFixed(2).replace('.', ',') + ' ГБ' : (Math.round(mb * 100) / 100).toString().replace('.', ',') + ' МБ';
  const baseName = p => String(p || '').split(/[\\/]/).pop();
  const hue = name => { let h = 0; for (const ch of String(name || '?')) h = (h * 31 + ch.codePointAt(0)) >>> 0; return h % 360; };
  const kindCls = k => k === 'FUNNY' ? ' funny' : k === 'DEFUSE' ? ' defuse' : k === 'GRENADE' ? ' grenade' : '';

  const S = {
    status: null, view: 'cut', step: 'drop', upload: null, info: null,
    selectedPlayers: new Set(), selectedCats: new Set(), quality: 'hevc26',
    job: null, pollTimer: null, busyTimer: null, library: [], dropReady: false,
    faceitOn: true, faceit: {}, faceitCache: {}, faceitFor: null, faceitState: 'idle', faceitReq: 0, faceitDownUntil: 0, killfeed: true,
    cutIndex: {}, singleMode: false, modalPlayer: null, clipInfo: null, twoPov: false, silent: true, fx: false,
    clipPovData: null, clipViewer: null, singleCtx: null, singleOpts: null,
    moments: null, momFilter: 'all', momQuery: '', momExpanded: new Set(), momSavedExpanded: null, momSort: 'name', outDirMode: null, outDirDraft: '', cameFromBase: false,
    accel: { gpu_encode: false, overlap_encode: false, parallel_pov: false, low_impact: false },
    gpu: { available: false, label: 'не найден', hevc: null, h264: null },
    update: { info: null, status: null, checkBusy: false, pollTimer: null, notesVersion: '', dismissed: '' }
  };

  // индикатор прогресса: 44 сегмента
  const segbar = $('segbar');
  for (let i = 0; i < 44; i++) segbar.appendChild(document.createElement('i'));

  /* ---------------- helpers ---------------- */
  function toast(msg, isErr) {
    const t = $('toast'); t.textContent = msg; t.classList.toggle('err', !!isErr); t.classList.add('on');
    clearTimeout(toast._t); toast._t = setTimeout(() => t.classList.remove('on'), isErr ? 4200 : 2400);
  }
  const STEP_NUM = { drop: 1, busy: 1, setup: 2, progress: 3, done: 4 };
  const VIEW_OF_STEP = { drop: 'v-home', busy: 'v-home', setup: 'v-setup', progress: 'v-progress', done: 'v-done' };
  const ALL_VIEWS = ['v-home', 'v-setup', 'v-progress', 'v-done', 'v-library', 'v-moments'];

  function canGo(k) {
    if (S.step === 'busy') return false;
    if (k === 1) return true;
    if (k === 2) return !!S.info && !!S.upload;
    if (k === 3) return !!S.job;
    if (k === 4) return !!(S.job && S.job.state === 'done' && (S.job.results || []).length);
    return false;
  }
  function updateRail() {
    const n = (S.view === 'library' || S.view === 'moments') ? 0 : (STEP_NUM[S.step] || 1);
    document.querySelectorAll('.rail .step').forEach(el => {
      const k = +el.dataset.step;
      el.classList.toggle('on', n === k);
      el.classList.toggle('done', n > k);
      const c = canGo(k);
      el.classList.toggle('clickable', c);
      el.setAttribute('aria-disabled', c ? 'false' : 'true');
    });
    const lib = $('railLib');
    lib.classList.toggle('on', S.view === 'library');
    const mom = $('railMom');
    if (mom) mom.classList.toggle('on', S.view === 'moments');
    document.querySelector('.rail').classList.toggle('locked', S.step === 'busy' || !!(S.job && S.job.state === 'running'));
    updateJobPill();
  }

  // Плавающий индикатор нарезки справа снизу: виден на других вкладках, пока задача выполняется.
  function updateJobPill(job) {
    const pill = $('jobPill');
    if (!pill) return;
    const j = job || S.job;
    const running = !!(j && j.state === 'running');
    const show = running && !(S.view === 'cut' && S.step === 'progress');
    pill.hidden = !show;
    if (!show) return;
    let frac = Math.max(0, Math.min(1, Number(j.frac) || 0));
    if (running) frac = Math.min(frac, 0.99);
    const pct = Math.floor(frac * 100);
    const pctEl = $('jobPillPct'); if (pctEl) pctEl.textContent = String(pct);
    const ring = $('jobPillRing'); if (ring) ring.style.strokeDashoffset = (100.531 * (1 - frac)).toFixed(2);
    const bar = $('jobPillBar'); if (bar) bar.style.width = (frac * 100).toFixed(1) + '%';
    const stageTxt = STAGE_RU[j.stage] || j.stage || 'Нарезка';
    const doneN = (j.done_clips || []).length;
    const stEl = $('jobPillStage');
    if (stEl) stEl.textContent = stageTxt + (j.total_clips ? ' · ' + Math.min(doneN, j.total_clips) + '/' + j.total_clips : '');
    const now = j.finished || Date.now() / 1000;
    const tmEl = $('jobPillTime'); if (tmEl) tmEl.textContent = fmtClock(now - (j.started || now));
  }

  // Вход в «свой» фуллскрин плеера: stage переносится в body (чтобы не обрезался clip-path модалки),
  // окно Tauri разворачивается на весь экран; хотспоты и зум работают внутри 16:9 канваса.
  function enterPlayerFs(stage, player) {
    const parent = stage.parentNode;
    const next = stage.nextSibling;
    if (parent) { try { parent.removeChild(stage); } catch (e) { /* ignore */ } }
    document.body.appendChild(stage);
    playerFs = { stage, player, parent, next };
    stage.classList.add('player-fs');
  }
  function exitPlayerFsGlobal() {
    if (!playerFs) return false;
    const cur = playerFs;
    playerFs = null;
    cur.stage.classList.remove('player-fs');
    if (cur.parent && cur.stage.parentNode !== cur.parent) {
      const ref = cur.next && cur.next.parentNode === cur.parent ? cur.next : null;
      try { cur.parent.insertBefore(cur.stage, ref); } catch (e) { try { cur.parent.appendChild(cur.stage); } catch (e2) { /* ignore */ } }
    }
    try {
      const pr = cur.player && cur.player.setFullscreen ? cur.player.setFullscreen(false) : null;
      if (pr && pr.catch) pr.catch(() => {});
    } catch (e) { /* ignore */ }
    try { cur.stage.dispatchEvent(new Event('playerfschange')); } catch (e) { /* ignore */ }
    return true;
  }

  function destroyDonePlayers() {
    const grid = $('clipGrid');
    if (grid) grid.querySelectorAll('.pov-stage').forEach(st => {
      if (st._player) { try { st._player.destroy(); } catch (e) { /* ignore */ } st._player = null; }
    });
    if (activePovViewer) { try { activePovViewer.destroy(); } catch (e) { /* ignore */ } activePovViewer = null; }
  }

  // Освободить все видеофайлы перед стартом нарезки: WebView2/плеер не должны держать старые клипы,
  // иначе на Windows замена файла при перерезании может получить «Отказано в доступе».
  function releaseAllMedia() {
    destroyDonePlayers();
    if (!$('clipModal').hidden) { try { closeClip(); } catch (e) { /* ignore */ } }
    document.querySelectorAll('video').forEach(v => { try { v.pause(); v.removeAttribute('src'); v.load(); } catch (e) { /* ignore */ } });
    const grid = $('clipGrid'); if (grid) grid.innerHTML = '';
    const st = $('cmStage'); if (st) { st.innerHTML = ''; st.className = 'pov-stage'; }
    const note = $('cmPovNote'); if (note) { note.hidden = true; note.innerHTML = ''; }
    updateJobPill();
  }
  function showStep(step) {
    if (step !== 'done') destroyDonePlayers();
    S.view = 'cut';
    S.step = step;
    const cur = VIEW_OF_STEP[step] || 'v-home';
    ALL_VIEWS.forEach(id => $(id).classList.toggle('active', id === cur));
    const busy = step === 'busy';
    $('dropzone').classList.toggle('analyzing', busy);
    $('dropNormal').hidden = busy;
    $('dropBusy').hidden = !busy;
    updateRail();
    window.scrollTo({ top: 0 });
  }
  function showView(view) {
    if (view === 'library') {
      S.view = 'library';
      ALL_VIEWS.forEach(id => $(id).classList.toggle('active', id === 'v-library'));
      updateRail();
      renderLibrary();
      loadLibrary();
      loadMoments();
      window.scrollTo({ top: 0 });
    } else if (view === 'moments') {
      S.view = 'moments';
      ALL_VIEWS.forEach(id => $(id).classList.toggle('active', id === 'v-moments'));
      updateRail();
      renderMoments();
      loadMoments();
      window.scrollTo({ top: 0 });
    } else {
      showStep(S.step);
    }
  }

  /* ---------------- boot ---------------- */
  async function boot() {
    try {
      const st = await invoke('get_status');
      S.status = st;
      S.accel = Object.assign({ gpu_encode: false, overlap_encode: false, parallel_pov: false, low_impact: false }, st.accel || {});
      S.gpu = Object.assign({ available: false, label: 'не найден', hevc: null, h264: null }, st.gpu || {});
      S.killfeed = st.killfeed !== false;
      applyKillfeedSwitch();
      try {
        const fc = await invoke('get_faceit_cache');
        if (fc && typeof fc === 'object') S.faceitCache = fc;
      } catch (e) { /* ignore */ }
      $('outDir').textContent = st.out_dir;
      $('btnOpenOut').title = 'Открыть папку ' + st.out_dir;
      $('elevWarn').hidden = !st.elevated;
      $('elevRestart').addEventListener('click', () => invoke('restart_unelevated').catch(e => toast(String(e), true)));
      $('qualitySel').innerHTML = st.qualities.map(q => `<option value="${esc(q.key)}">${esc(q.label)}</option>`).join('');
      S.quality = st.default_quality || 'hevc26';
      $('qualitySel').value = S.quality;
      $('qualitySel').addEventListener('change', e => { S.quality = e.target.value; if (S.info) refreshSelection(); });
      try { S.faceitOn = localStorage.getItem('hltc.faceit') !== '0'; } catch (e) { S.faceitOn = true; }
      applyFaceitSwitch();
      try { S.twoPov = localStorage.getItem('hltc.twopov.v1') === '1'; } catch (e) { S.twoPov = false; }
      applyTwopovSwitch();
      try { S.silent = localStorage.getItem('hltc.silent.v1') !== '0'; } catch (e) { S.silent = true; }
      applySilentSwitch();
      $('silentToggle').addEventListener('click', () => {
        S.silent = !S.silent;
        try { localStorage.setItem('hltc.silent.v1', S.silent ? '1' : '0'); } catch (e) { /* ignore */ }
        applySilentSwitch();
        toast(S.silent ? 'Тихая запись включена: CS2 будет скрыт, звук приглушён' : 'Тихая запись выключена: CS2 будет виден на экране');
      });
      try { S.fx = localStorage.getItem('hltc.fx.v1') === '1'; } catch (e) { S.fx = false; }
      applyFxSwitch();
      $('fxToggle').addEventListener('click', () => {
        S.fx = !S.fx;
        try { localStorage.setItem('hltc.fx.v1', S.fx ? '1' : '0'); } catch (e) { /* ignore */ }
        applyFxSwitch();
        toast(S.fx ? 'Эффекты включены: «Headshot!», озвучка мультикилов и вспышка на килах' : 'Эффекты выключены: клипы будут чистыми');
      });
      $('twopovToggle').addEventListener('click', () => {
        S.twoPov = !S.twoPov;
        try { localStorage.setItem('hltc.twopov.v1', S.twoPov ? '1' : '0'); } catch (e) { /* ignore */ }
        applyTwopovSwitch();
        toast(S.twoPov ? '2 POV включён: клипы будут с двух сторон (split-screen)' : '2 POV выключен');
        if (S.info && S.step === 'setup') refreshSelection();
      });
      $('killfeedToggle').addEventListener('click', toggleKillfeed);
      $('faceitToggle').addEventListener('click', () => {
        S.faceitOn = !S.faceitOn;
        try { localStorage.setItem('hltc.faceit', S.faceitOn ? '1' : '0'); } catch (e) { /* ignore */ }
        if (!S.faceitOn) { S.faceit = {}; S.faceitFor = null; S.faceitReq++; }
        applyFaceitSwitch();
        if (S.info && S.step === 'setup') {
          if (S.faceitOn) { renderPlayers(); loadFaceit(); } else renderPlayers();
        }
      });
      // картинка аватарки не загрузилась → Steam-аватар → буква
      ['listAlly', 'listEnemy'].forEach(id => $(id).addEventListener('error', e => {
        const img = e.target;
        if (!img || !img.classList || !img.classList.contains('avimg')) return;
        const d = S.faceit[img.dataset.sid || ''];
        if (d && d.steam_avatar && img.src !== d.steam_avatar) { img.src = d.steam_avatar; return; }
        img.remove();
      }, true));
      // моменты игрока: кнопка в строке игрока → модалка, действия в списках → нарезка/просмотр
      ['listAlly', 'listEnemy'].forEach(id => $(id).addEventListener('click', e => {
        const b = e.target.closest('[data-moments]');
        if (!b) return;
        e.preventDefault(); e.stopPropagation();
        openMoments(b.dataset.moments);
      }));
      $('pmList').addEventListener('click', handleRowAction);
      $('prevList').addEventListener('click', handleRowAction);
      $('pmClose').addEventListener('click', closeMoments);
      $('cmClose').addEventListener('click', closeClip);
      $('cmFolder').addEventListener('click', () => { if (S.clipInfo) invoke('open_folder', { slug: S.clipInfo.slug }).catch(e => toast(String(e), true)); });
      document.querySelectorAll('[data-close-modal]').forEach(el => el.addEventListener('click', () => {
        if (el.dataset.closeModal === 'clip') closeClip();
        else if (el.dataset.closeModal === 'settings') closeSettingsModal();
        else closeMoments();
      }));
      document.addEventListener('keydown', e => {
        if (e.key === 'Escape') {
          if (playerFs) { e.preventDefault(); exitPlayerFsGlobal(); return; }
          if (document.fullscreenElement) return; // сначала выходим из фуллскрина (стандартное поведение)
          if (activePovViewer && activePovViewer.isOpen()) { e.preventDefault(); activePovViewer.close(); return; }
          if (!$('clipModal').hidden) closeClip();
          else if (!$('singleCutModal').hidden) closeSingleCutModal();
          else if (!$('momentsModal').hidden) closeMoments();
          else if (!$('outDirModal').hidden && S.outDirMode === 'change') closeOutDirModal();
          else if (!$('settingsModal').hidden) closeSettingsModal();
          else if (!$('upCard').hidden) closeUpdateCard();
          return;
        }
      });
      renderTicker(st);
      setupDragDrop();
      setupMoments();
      setupOutDirModal();
      setupSingleCutModal();
      setupSettings();
      setupUpdate();
      updateRail();
      setTimeout(() => checkForUpdates(false), 900);
      if (st.needs_out_dir) {
        // первый запуск: сначала спрашиваем, куда сохранять хайлайты
        openOutDirModal('first');
      } else {
        loadLibrary();
        loadMoments();
      }
      if (st.job_running) {
        const job = await invoke('get_job');
        if (job && job.state === 'running') {
          S.job = job; showStep('progress'); renderProgress(S.job); pollJob();
        }
      }
    } catch (e) {
      toast('Не получилось запустить HAYLAYTCS: ' + e, true);
    }
  }

  function renderTicker(st) {
    const cs2 = st.cs2 ? 'CS2 <b>НАЙДЕН</b>' : '<span class="bad">CS2 НЕ НАЙДЕН</span>';
    const hlae = st.hlae ? 'HLAE <b>ГОТОВ</b>' : '<span class="bad">HLAE НЕ НАЙДЕН</span>';
    const items = [
      `HAYLAYTCS <b>v${esc(st.version)}</b>`, cs2, hlae, 'HEVC <b>1080P60</b>', 'JUMP-CUT <b>10С → 4С / 5С</b>',
      'УБИЙСТВА ГРАНАТАМИ', 'СМЕШНЫЕ СМЕРТИ', 'POV КАЖДОГО ИГРОКА', 'КЛИПЫ → <b>' + esc(String(st.out_dir).toUpperCase()) + '</b>', 'ВСЁ ЛОКАЛЬНО'
    ].map(t => `<span>${t}</span>`).join('');
    $('tk').innerHTML = items + items;
  }

  /* ---------------- step 1: file ---------------- */
  const dz = $('dropzone');
  dz.addEventListener('click', async () => {
    if (S.step === 'busy') return;
    try {
      const sel = await TAURI.dialog.open({ multiple: false, directory: false, title: 'Выбери демку CS2', filters: [{ name: 'Демки CS2', extensions: ['dem', 'zst', 'gz', 'bz2'] }] });
      if (sel) { const p = Array.isArray(sel) ? sel[0] : sel; if (p) analyzePath(String(p)); }
    } catch (e) { toast('Не получилось открыть выбор файла: ' + e, true); }
  });
  dz.addEventListener('keydown', e => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); dz.click(); } });

  async function setupDragDrop() {
    try {
      const webview = TAURI.webview.getCurrentWebview();
      await webview.onDragDropEvent(event => {
        const p = event.payload || {};
        if (p.type === 'enter' || p.type === 'over') {
          if (S.view === 'cut' && S.step === 'drop') dz.classList.add('over');
        } else if (p.type === 'leave') {
          dz.classList.remove('over');
        } else if (p.type === 'drop') {
          dz.classList.remove('over');
          const paths = p.paths || [];
          if (!paths.length) return;
          if (S.job && S.job.state === 'running') { toast('Идёт нарезка — дождись окончания', true); return; }
          if (S.step !== 'busy') analyzePath(paths[0]);
        }
      });
      S.dropReady = true;
    } catch (e) { console.warn('drag-drop недоступен', e); }
  }

  async function analyzePath(path) {
    const nm = String(path || '').toLowerCase();
    if (!/\.(dem|zst|gz|bz2)$/.test(nm)) { toast('Нужен файл демки: .dem, .dem.zst, .dem.gz или .dem.bz2', true); return; }
    if (S.job && S.job.state === 'running') { toast('Идёт нарезка — дождись окончания', true); return; }
    if (S.status && S.status.needs_out_dir) {
      if ($('outDirModal').hidden) openOutDirModal('first');
      toast('Сначала выбери папку для сохранения хайлайтов', true);
      return;
    }
    $('busyFile').textContent = baseName(path);
    let bi = 0;
    $('busyStage').textContent = BUSY_STAGES[0];
    clearInterval(S.busyTimer);
    S.busyTimer = setInterval(() => { bi = Math.min(bi + 1, BUSY_STAGES.length - 1); $('busyStage').textContent = BUSY_STAGES[bi]; }, 650);
    showStep('busy');
    try {
      const info = await invoke('analyze_demo', { path });
      clearInterval(S.busyTimer); S.busyTimer = null;
      S.info = info;
      S.upload = { id: info.upload_id, name: info.name };
      S.selectedPlayers = new Set();
      S.selectedCats = new Set(S.status.default_categories || []);
      S.quality = S.status.default_quality || 'hevc26';
      $('qualitySel').value = S.quality;
      S.job = null;
      S.cutIndex = {}; S.singleMode = false; closeClip(); closeMoments();
      S.faceit = {}; S.faceitFor = null; S.faceitState = 'idle'; S.faceitReq++;
      renderSetup();
      showStep('setup');
      loadMoments();
    } catch (e) {
      clearInterval(S.busyTimer); S.busyTimer = null;
      showStep('drop');
      toast(String(e), true);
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
  function applySilentSwitch() {
    const b = $('silentToggle'), t = $('silentTxt');
    if (!b || !t) return;
    b.setAttribute('aria-pressed', S.silent ? 'true' : 'false');
    t.textContent = S.silent ? 'Тихая запись: вкл' : 'Тихая запись: выкл';
  }
  function applyFxSwitch() {
    const b = $('fxToggle'), t = $('fxTxt');
    if (!b || !t) return;
    b.setAttribute('aria-pressed', S.fx ? 'true' : 'false');
    t.textContent = S.fx ? 'Эффекты: вкл' : 'Эффекты: выкл';
  }
  function applyKillfeedSwitch() {
    const b = $('killfeedToggle'), t = $('killfeedTxt');
    if (!b || !t) return;
    const on = S.killfeed !== false;
    b.setAttribute('aria-pressed', on ? 'true' : 'false');
    t.textContent = on ? 'Киллфид: вкл' : 'Киллфид: выкл';
  }
  function applyTwopovSwitch() {
    const b = $('twopovToggle'), t = $('twopovTxt');
    if (!b || !t) return;
    b.setAttribute('aria-pressed', S.twoPov ? 'true' : 'false');
    t.textContent = S.twoPov ? '2 POV: взгляд противника' : '2 POV: выкл';
  }
  function applyFaceitSwitch() {
    const b = $('faceitToggle'), t = $('faceitTxt');
    if (!b || !t) return;
    b.setAttribute('aria-pressed', S.faceitOn ? 'true' : 'false');
    b.classList.toggle('loading', S.faceitOn && S.faceitState === 'loading');
    b.classList.toggle('err', S.faceitOn && S.faceitState === 'err');
    t.textContent = !S.faceitOn ? 'FACEIT: выкл' : S.faceitState === 'loading' ? 'FACEIT: загружаю…' : S.faceitState === 'err' ? 'FACEIT недоступен' : 'FACEIT: аватарки и уровни';
  }
  function loadFaceit() {
    const info = S.info;
    if (!info || !S.faceitOn) return;
    if (S.faceitFor === info.upload_id) return;
    if (!S.status || !S.status.me) return;
    const ids = (info.meta.players || []).map(p => String(p.steamid || '')).filter(s => /^\d{17}$/.test(s));
    if (!ids.length) return;
    const req = ++S.faceitReq;
    S.faceitFor = info.upload_id;
    S.faceitState = 'loading';
    applyFaceitSwitch();
    const ctl = new AbortController();
    const to = setTimeout(() => ctl.abort(), 25000);
    fetch(FACEIT_WORKER + '/players?steamids=' + encodeURIComponent(ids.join(',')), { signal: ctl.signal, cache: 'no-store' })
      .then(r => { if (!r.ok) throw new Error('http ' + r.status); return r.json(); })
      .then(d => {
        clearTimeout(to);
        if (req !== S.faceitReq) return;
        if (!d || !d.ok || !d.players) throw new Error('bad response');
        S.faceit = Object.assign({}, S.faceitCache, d.players);
        for (const [sid, p] of Object.entries(d.players)) S.faceitCache[sid] = p;
        S.faceitState = 'ok';
        S.faceitDownUntil = 0;
        invoke('cache_faceit', { players: d.players }).catch(() => {});
        if (S.info === info && S.step === 'setup') renderPlayers();
        applyFaceitSwitch();
      })
      .catch(() => {
        clearTimeout(to);
        if (req !== S.faceitReq) return;
        S.faceitFor = null;
        S.faceitState = 'err';
        S.faceitDownUntil = Date.now() + 30000;
        applyFaceitSwitch();
      });
  }

  // Перед нарезкой убеждаемся, что для всех игроков демки есть уровни FACEIT:
  // берём из кэша, недостающие запрашиваем у воркера (без падений, если сети нет).
  async function ensureFaceitForCut(steamids) {
    const ids = [...new Set((steamids || []).map(String).filter(s => /^\d{17}$/.test(s)))];
    const missing = [];
    for (const sid of ids) {
      if (!S.faceit[sid] && S.faceitCache[sid]) S.faceit[sid] = S.faceitCache[sid];
      const d = S.faceit[sid] || S.faceitCache[sid];
      if (!d || d.level == null) missing.push(sid);
    }
    if (!S.faceitOn || !missing.length || Date.now() < (S.faceitDownUntil || 0)) {
      for (const sid of ids) if (!S.faceit[sid] && S.faceitCache[sid]) S.faceit[sid] = S.faceitCache[sid];
      return;
    }
    try {
      const ctl = new AbortController();
      const to = setTimeout(() => ctl.abort(), 7000);
      const r = await fetch(FACEIT_WORKER + '/players?steamids=' + encodeURIComponent(missing.slice(0, 20).join(',')), { signal: ctl.signal, cache: 'no-store' });
      clearTimeout(to);
      if (r.ok) {
        const d = await r.json();
        if (d && d.ok && d.players) {
          for (const [sid, p] of Object.entries(d.players)) { S.faceit[sid] = p; S.faceitCache[sid] = p; }
          invoke('cache_faceit', { players: d.players }).catch(() => {});
          S.faceitDownUntil = 0;
        }
      } else {
        S.faceitDownUntil = Date.now() + 30000;
      }
    } catch (e) {
      S.faceitDownUntil = Date.now() + 30000;
    }
    for (const sid of ids) if (!S.faceit[sid] && S.faceitCache[sid]) S.faceit[sid] = S.faceitCache[sid];
  }

  // Компактные данные FACEIT для бэкенда (уровни/ники для киллфида).
  function faceitPayload(steamids) {
    const out = {};
    for (const sid of new Set((steamids || []).map(String))) {
      const p = S.faceit[sid] || S.faceitCache[sid];
      if (p) out[sid] = { level: p.level != null ? p.level : null, elo: p.elo != null ? p.elo : null, nickname: p.nickname || null, source: p.source || null };
    }
    return out;
  }

  function playerRowHtml(p, idx, isMe, on, disabled, moments) {
    const nm = String(p.name || '?');
    const m = nm.match(/[\p{L}\p{N}]/u);
    const ch = m ? m[0] : (Array.from(nm)[0] || '?');
    const fd = S.faceitOn ? S.faceit[p.steamid] : null;
    const img = fd && fd.avatar ? `<img class="avimg" src="${esc(fd.avatar)}" alt="" referrerpolicy="no-referrer" data-sid="${esc(p.steamid)}">` : '';
    let face = '';
    if (fd) {
      if (fd.level != null) {
        face = `<span class="lv" style="${lvlStyle(fd.level)}">LVL ${esc(fd.level)}</span>` + (fd.elo != null ? `<span class="elo">${esc(fd.elo)}</span>` : '');
      } else if (fd.source === 'steam') {
        face = '<span class="lv steam">STEAM</span>' + (fd.nickname ? `<span class="elo">${esc(fd.nickname)}</span>` : '');
      }
    }
    const title = fd && fd.source === 'faceit' && fd.nickname ? ` title="FACEIT: ${esc(fd.nickname)}${fd.elo != null ? ' · ' + esc(fd.elo) + ' Elo' : ''}"` : '';
    const momBtn = moments > 0 ? `<button class="pbtn" type="button" data-moments="${esc(p.steamid)}" title="Показать все моменты игрока">МОМЕНТЫ <b>${moments}</b></button>` : '';
    return `<label class="pc${on && !disabled ? ' on' : ''}${disabled ? ' disabled' : ''}" data-sid="${esc(p.steamid)}"${title}>` +
      `<input type="checkbox" ${on && !disabled ? 'checked' : ''} ${disabled ? 'disabled' : ''}>` +
      `<span class="num">${String(idx + 1).padStart(2, '0')}</span>` +
      `<span class="av" style="--h:${hue(nm)}">${esc(ch.toUpperCase())}${img}</span>` +
      `<span class="pcol"><span class="nm">${esc(p.name)}</span><span class="pface">${face}</span></span>${isMe ? '<span class="you">ты</span>' : ''}${momBtn}` +
      `<span class="box"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3.8" stroke-linecap="round" stroke-linejoin="round"><path d="m5 12.5 4.5 4.5L19 7.5"/></svg></span></label>`;
  }

  function renderSetup() {
    const info = S.info, meta = info.meta, score = meta.score || {};
    $('sbMap').textContent = String(meta.map || 'CS2').toUpperCase();
    $('sbCT').textContent = score.CT || 0;
    $('sbT').textContent = score.T || 0;
    renderPlayers(); renderCats(); refreshSelection();
    loadFaceit();
  }

  function renderPlayers() {
    const info = S.info, me = info.me || S.status.me;
    const counts = allCountsByPlayer();
    const players = info.meta.players.map(p => ({ ...p }));
    const meP = players.find(p => p.steamid === me.steamid);
    const myTeam = (meP && meP.team) ? meP.team : ((players[0] && players[0].team) || 'CT');
    const sortFn = (a, b) => {
      if (a.steamid === me.steamid) return -1;
      if (b.steamid === me.steamid) return 1;
      return (counts[b.steamid] || 0) - (counts[a.steamid] || 0) || a.name.localeCompare(b.name);
    };
    const mine = players.filter(p => p.team === myTeam).sort(sortFn);
    const enemy = players.filter(p => p.team !== myTeam).sort(sortFn);
    const row = (p, i) => {
      const c = counts[p.steamid] || 0;
      return playerRowHtml(p, i, p.steamid === me.steamid, S.selectedPlayers.has(p.steamid), c === 0, c);
    };
    $('listAlly').innerHTML = mine.map(row).join('');
    $('listEnemy').innerHTML = enemy.map(row).join('');
    $('cntAlly').textContent = plural(mine.length, 'игрок', 'игрока', 'игроков');
    $('cntEnemy').textContent = plural(enemy.length, 'игрок', 'игрока', 'игроков');
    document.querySelectorAll('.plist .pc').forEach(el => {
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
    $('cats').innerHTML = cats.map(c => {
      const on = S.selectedCats.has(c.key);
      return `<label class="cat${on ? ' on' : ''}" data-key="${esc(c.key)}">` +
        `<input type="checkbox" ${on ? 'checked' : ''}>` +
        `<span class="box"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3.8" stroke-linecap="round" stroke-linejoin="round"><path d="m5 12.5 4.5 4.5L19 7.5"/></svg></span>` +
        `<span class="ct"><b>${esc(c.label)} <span class="num zero" id="ccount-${esc(c.key)}">0</span></b><small>${esc(c.hint)}</small></span></label>`;
    }).join('');
    $('cats').querySelectorAll('.cat').forEach(el => {
      const cb = el.querySelector('input');
      cb.addEventListener('change', () => {
        const key = el.dataset.key;
        if (cb.checked) S.selectedCats.add(key); else S.selectedCats.delete(key);
        el.classList.toggle('on', cb.checked);
        refreshSelection();
      });
    });
  }

  function povTargetCount(h) {
    if (!h) return 0;
    if (h.kind === 'FUNNY') return (h.funny && (h.funny.attacker || h.funny.attacker_steamid)) ? 1 : 0;
    const seen = new Set();
    const me = String(h.player || '').trim().toLowerCase();
    (h.kills || []).forEach(k => {
      const n = String(k.victim || '').trim().toLowerCase();
      if (n && n !== me) seen.add(n);
    });
    return seen.size;
  }
  function estimateSeconds(list) {
    let rec = 0, enc = 0, extraRec = 0, extraEnc = 0, extraPasses = 0;
    const pls = new Set(), povPlayers = new Set();
    list.forEach(h => {
      pls.add(h.steamid);
      let segDur = 0;
      (h.segments || [[h.start_tick, h.end_tick]]).forEach(([s, e]) => { segDur += (e - s) / 64; });
      rec += segDur; enc += h.duration * 0.8;
      if (S.twoPov) {
        const n = povTargetCount(h);
        if (n > 0) {
          extraPasses += n;
          extraRec += segDur * n;
          extraEnc += h.duration * 0.8 * n;
          if (h.kind === 'FUNNY') {
            const a = h.funny && h.funny.attacker;
            if (a) povPlayers.add(String(a).trim().toLowerCase());
          } else {
            (h.kills || []).forEach(k => { const nm = String(k.victim || '').trim().toLowerCase(); if (nm) povPlayers.add(nm); });
          }
        }
      }
    });
    // HQ-пресеты кодируются дольше (медленнее preset и ниже CRF)
    const qk = S.quality || 'hevc26';
    const kf = (qk === 'hevc20_10' || qk === 'hevc18') ? 2.2 : qk === 'h264_17' ? 2.0 : qk === 'hevc22' ? 1.1 : qk === 'h264' ? 1.2 : 1;
    const base = rec + enc * kf + pls.size * 17 + list.length * 2.2;
    if (!S.twoPov || extraPasses === 0) return base;
    // каждый проход POV — отдельная запись и кодирование клипа (по проходу на жертву)
    return base + extraRec + extraEnc * kf + povPlayers.size * 17 + extraPasses * 2.2;
  }

  function refreshSelection() {
    const list = filterHighlights();
    const pls = S.selectedPlayers;
    (S.status.categories || []).forEach(c => {
      const el = $('ccount-' + c.key);
      if (!el) return;
      const n = S.info.highlights.filter(h => pls.has(h.steamid) && (h.reasons || [h.category]).includes(c.key)).length;
      if (el.textContent !== String(n)) { el.textContent = n; el.classList.remove('bump'); void el.offsetWidth; el.classList.add('bump'); }
      el.classList.toggle('zero', n === 0);
    });
    const dur = list.reduce((a, h) => a + h.duration, 0);
    const eta = estimateSeconds(list);
    const povN = S.twoPov ? list.reduce((a, h) => a + povTargetCount(h), 0) : 0;
    $('dClips').textContent = list.length;
    $('dDur').textContent = fmtDur(dur);
    $('dEta').textContent = !list.length ? '—' : (eta >= 90 ? '≈ ' + Math.round(eta / 60) + ' мин' : '≈ ' + Math.round(eta) + ' с') + (povN ? ' · +' + povN + ' POV' : '');
    const names = S.info.meta.players.filter(p => pls.has(p.steamid)).map(p => p.name);
    const dp = $('dPlayers');
    dp.textContent = names.length ? (names.length === 1 ? names[0] : names.length + '') : '—';
    dp.title = names.join(', ');
    const btn = $('btnStart');
    const lbl = btn.firstElementChild;
    if (!pls.size) { btn.disabled = true; lbl.textContent = 'Выбери игроков'; }
    else if (!list.length) { btn.disabled = true; lbl.textContent = 'Нет моментов — включи типы'; }
    else { btn.disabled = false; lbl.textContent = 'Нарезать ' + plural(list.length, 'клип', 'клипа', 'клипов'); }
    $('prevCnt').textContent = list.length;
    $('prevList').innerHTML = list.map(h => {
      const tags = (h.tags || []).filter(t => t !== 'FUNNY DEATH').map(tagRu).join(' · ');
      const cut = h.cut_seconds > 0.05 ? `<span class="cut">−${h.cut_seconds.toFixed(1)} с</span>` : '';
      const cc = cutClipInfo(h.id);
      const btn = cc
        ? `<button class="pact watch" type="button" data-view-hid="${esc(h.id)}">Смотреть</button>` +
          `<button class="pact" type="button" data-recut-hid="${esc(h.id)}">Перерезать</button>`
        : `<button class="pact" type="button" data-cut-hid="${esc(h.id)}">Нарезать</button>`;
      return `<div class="prow"><span class="k${kindCls(h.kind)}">${esc(KIND_RU[h.kind] || h.kind)}</span><span class="who">${esc(h.player)}</span>` +
        `<span class="meta">R${h.round}${tags ? ' · ' + esc(tags) : ''}</span>${cut}<span class="d">${h.duration.toFixed(1)} с</span>${btn}</div>`;
    }).join('') || '<div class="prow" style="color:var(--dim)">Ничего не выбрано</div>';
  }

  /* ---------------- моменты игрока / точечная нарезка ---------------- */
  function findHighlight(hid) { return S.info ? S.info.highlights.find(h => h.id === hid) : null; }
  function cutClipInfo(hid) {
    if (S.cutIndex[hid]) return S.cutIndex[hid];
    if (!S.upload) return null;
    for (const m of S.library) {
      if (m.demo_name !== S.upload.name) continue;
      const c = (m.clips || []).find(c => c.id === hid && c.file && c.status !== 'error');
      if (c) return { slug: m.slug, file: c.file, duration: c.duration, size_mb: c.size_mb, player: c.player, round: c.round, kind: c.kind, pov1_file: c.pov1_file, pov2_file: c.pov2_file, pov2_player: c.pov2_player, duel_layout: c.duel_layout, duel_dead_at: c.duel_dead_at };
    }
    return null;
  }
  function clipUrl(slug, file) {
    const out = S.status ? S.status.out_dir : '';
    return TAURI.core.convertFileSrc(out + '\\' + slug + '\\' + String(file).replace(/\//g, '\\'));
  }
  function openMoments(sid) {
    if (!S.info) return;
    const p = (S.info.meta.players || []).find(x => x.steamid === sid);
    if (!p) return;
    S.modalPlayer = sid;
    const list = S.info.highlights.filter(h => h.steamid === sid).sort((a, b) => b.score - a.score || a.start_tick - b.start_tick);
    const fd = S.faceitOn ? S.faceit[sid] : null;
    const nm = String(p.name || '?');
    const mm = nm.match(/[\p{L}\p{N}]/u);
    const ch = mm ? mm[0] : (Array.from(nm)[0] || '?');
    const av = $('pmAv');
    av.style.setProperty('--h', String(hue(nm)));
    av.innerHTML = esc(ch.toUpperCase()) + (fd && fd.avatar ? `<img src="${esc(fd.avatar)}" alt="" referrerpolicy="no-referrer">` : '');
    const im = av.querySelector('img');
    if (im) im.addEventListener('error', () => { if (fd && fd.steam_avatar && im.src !== fd.steam_avatar) im.src = fd.steam_avatar; else im.remove(); });
    const me = (S.info.me || S.status.me).steamid;
    $('pmName').textContent = nm + (sid === me ? ' · ты' : '');
    let meta = '';
    if (fd && fd.level != null) {
      meta += `<span class="lv" style="${lvlStyle(fd.level)}">LVL ${esc(fd.level)}</span>`;
      if (fd.elo != null) meta += `<span>${esc(fd.elo)} ELO</span>`;
    } else if (fd && fd.source === 'steam') {
      meta += `<span class="lv steam">STEAM</span><span>${esc(fd.nickname || '')}</span>`;
    }
    meta += `<span>${plural(list.length, 'момент', 'момента', 'моментов')}</span>`;
    const cutN = list.filter(h => cutClipInfo(h.id)).length;
    if (cutN) meta += `<span>· нарезано ${cutN}</span>`;
    $('pmMeta').innerHTML = meta;
    $('pmList').innerHTML = list.map(h => {
      const tags = (h.tags || []).filter(t => t !== 'FUNNY DEATH').map(tagRu).join(' · ');
      const cc = cutClipInfo(h.id);
      const cut = h.cut_seconds > 0.05 ? `<span class="cut">−${h.cut_seconds.toFixed(1)} с</span>` : '';
      const act = cc
        ? `<button class="act watch" type="button" data-view-hid="${esc(h.id)}">Смотреть</button>` +
          `<button class="act" type="button" data-recut-hid="${esc(h.id)}">Перерезать</button>`
        : `<button class="act" type="button" data-cut-hid="${esc(h.id)}">Нарезать</button>`;
      return `<div class="prow mrow${cc ? ' iscut' : ''}" data-hid="${esc(h.id)}"><span class="k${kindCls(h.kind)}">${esc(KIND_RU[h.kind] || h.kind)}</span>` +
        `<span class="who">Раунд ${h.round}</span><span class="meta">${tags ? esc(tags) : '—'}</span>${cut}` +
        `<span class="d">${h.duration.toFixed(1)} с</span>${act}</div>`;
    }).join('') || '<div class="empty"><b>Моментов нет</b></div>';
    $('momentsModal').hidden = false;
    syncBodyModal();
    setTimeout(() => { const f = $('pmList').querySelector('.act') || $('pmClose'); if (f) { try { f.focus(); } catch (e) { /* ignore */ } } }, 40);
  }
  function closeMoments() {
    $('momentsModal').hidden = true;
    S.modalPlayer = null;
    syncBodyModal();
  }
  function clipPovData(slug, c) {
    if (!c) return null;
    const file = String(c.file || '');
    const isDuel = /_2pov\.mp4$/i.test(file) || !!c.pov2_file;
    if (!isDuel) return null;
    let pov1 = c.pov1_file || '';
    // старые 2 POV-клипы: одиночный файл игрока лежит рядом с дуэлью
    if (!pov1 && /_2pov\.mp4$/i.test(file)) pov1 = file.replace(/_2pov\.mp4$/i, '.mp4');
    const dead = Number(c.duel_dead_at);
    return {
      slug: slug || c.slug || '', both: file, pov1, pov2: c.pov2_file || '',
      pov1Name: c.player || '', pov2Name: c.pov2_player || '',
      layout: c.duel_layout === 'arena_glass' ? 'arena_glass' : 'legacy',
      deadAt: Number.isFinite(dead) && dead > 0 ? dead : 0
    };
  }
  function povRect(layout, side) {
    const l = POV_LAYOUTS[layout] || POV_LAYOUTS.arena_glass;
    return l[side] || l.pov1;
  }

  function pauseOtherGridVideos(self) {
    const grid = $('clipGrid');
    if (!grid) return;
    grid.querySelectorAll('video').forEach(v => {
      if (v !== self && !v.paused) { try { v.pause(); } catch (e) { /* ignore */ } }
    });
  }

  /**
   * E · Arena Glass viewer: кастомный самостоятельный плеер (без нативных controls).
   * - панель управления: играть/пауза, время, перемотка, звук, громкость, фуллскрин;
   * - 2 POV: клик по окну POV плавно разворачивает одиночный POV на весь плеер,
   *   повторный клик по видео (или Esc вне фуллскрина) возвращает оба POV с тем же временем;
   * - в фуллскрине канвас 16:9 остаётся по центру, хотспоты и переключение POV работают.
   */
  function attachPovViewer(stage, cfg) {
    if (!stage) return null;
    const canvas = stage.querySelector('.pov-canvas');
    if (!canvas) return null;
    const main = canvas.querySelector(':scope > video');
    if (!main) return null;
    const hasPov = !!(cfg && (cfg.pov1 || cfg.pov2));
    stage.classList.toggle('has-pov', hasPov);
    stage.querySelectorAll(':scope > .pov-ctl').forEach(el => el.remove());
    canvas.querySelectorAll(':scope > .pov-spots, :scope > .pov-zoom').forEach(el => el.remove());

    let spots = null, zoom = null, tile = null, zvid = null, chip = null, deadSub = null, hit = null;
    let openSide = '';
    let hideTimer = 0, destroyed = false, seeking = false;

    const setDead = () => {
      if (!zoom || !zvid) return;
      const isDead = openSide === 'pov2' && cfg && cfg.deadAt > 0 && (zvid.currentTime || 0) >= cfg.deadAt - 0.04;
      zoom.classList.toggle('dead', isDead);
    };

    if (hasPov) {
      spots = document.createElement('div');
      spots.className = 'pov-spots';
      ['pov1', 'pov2'].forEach(side => {
        if (!cfg[side]) return;
        const r = povRect(cfg.layout, side);
        const b = document.createElement('button');
        b.type = 'button';
        b.className = 'pov-spot';
        b.dataset.side = side;
        b.style.left = r.left + '%';
        b.style.top = r.top + '%';
        b.style.width = r.width + '%';
        b.style.height = r.height + '%';
        b.style.borderRadius = r.radius || '0';
        b.style.clipPath = r.clip || '';
        const nm = side === 'pov1' ? (cfg.pov1Name || 'игрок') : (cfg.pov2Name || 'противник');
        b.setAttribute('aria-label', (side === 'pov1' ? 'Развернуть POV игрока: ' : 'Развернуть POV противника: ') + nm);
        b.title = (side === 'pov1' ? 'POV 1 · ' : 'POV 2 · ') + nm + ' — развернуть на весь экран';
        b.innerHTML = '<span class="pov-spot-hint">' + ICON_EXPAND + '<span>Клик — развернуть POV</span></span>';
        spots.appendChild(b);
      });
      zoom = document.createElement('div');
      zoom.className = 'pov-zoom';
      zoom.innerHTML =
        '<div class="pov-zoom-veil"></div>' +
        '<div class="pov-zoom-tile">' +
          '<video class="pov-zoom-video" playsinline preload="auto"></video>' +
          '<div class="pov-zoom-dead"><div class="pov-zoom-dead-card">' +
            '<span class="pov-zoom-dead-k"><i></i>POV ПРОТИВНИКА · <span class="pov-dead-sub"></span></span>' +
            '<b>УБИТ</b><span class="pov-zoom-dead-sub">POV противника завершён</span>' +
          '</div></div>' +
          '<div class="pov-zoom-chip"><i></i><span class="pov-chip-txt"></span></div>' +
          '<div class="pov-zoom-hit" aria-hidden="true"></div>' +
        '</div>';
      canvas.appendChild(spots);
      canvas.appendChild(zoom);
      tile = zoom.querySelector('.pov-zoom-tile');
      zvid = zoom.querySelector('.pov-zoom-video');
      chip = zoom.querySelector('.pov-chip-txt');
      deadSub = zoom.querySelector('.pov-dead-sub');
      hit = zoom.querySelector('.pov-zoom-hit');
    }

    // ---- кастомная панель управления ----
    const ctl = document.createElement('div');
    ctl.className = 'pov-ctl';
    ctl.innerHTML =
      '<button type="button" class="pov-btn pov-play" aria-label="Играть" title="Играть / пауза">' + ICON_PLAY + '</button>' +
      '<span class="pov-time">0:00 / 0:00</span>' +
      '<input class="pov-seek" type="range" min="0" max="1000" step="1" value="0" aria-label="Позиция в клипе">' +
      '<span class="pov-ctl-hint" hidden>' + ICON_EXPAND + '<span>Клик по видео — вернуть 2 POV</span><kbd>Esc</kbd></span>' +
      '<button type="button" class="pov-btn pov-mute" aria-label="Выключить звук" title="Звук">' + ICON_VOL + '</button>' +
      '<input class="pov-vol" type="range" min="0" max="100" step="1" value="100" aria-label="Громкость">' +
      '<button type="button" class="pov-btn pov-fs" aria-label="На весь экран" title="На весь экран">' + ICON_FS + '</button>';
    canvas.appendChild(ctl);
    const playBtn = ctl.querySelector('.pov-play');
    const timeEl = ctl.querySelector('.pov-time');
    const seek = ctl.querySelector('.pov-seek');
    const hintEl = ctl.querySelector('.pov-ctl-hint');
    const muteBtn = ctl.querySelector('.pov-mute');
    const vol = ctl.querySelector('.pov-vol');
    const fsBtn = ctl.querySelector('.pov-fs');

    const activeVideo = () => (openSide && zvid ? zvid : main);

    function syncControls() {
      const v = activeVideo();
      if (!v) return;
      const dur = isFinite(v.duration) && v.duration > 0 ? v.duration : 0;
      const cur = v.currentTime || 0;
      playBtn.innerHTML = v.ended ? ICON_REPLAY : v.paused ? ICON_PLAY : ICON_PAUSE;
      playBtn.setAttribute('aria-label', v.ended ? 'Повторить' : v.paused ? 'Играть' : 'Пауза');
      timeEl.textContent = fmtClock(cur) + ' / ' + (dur ? fmtClock(dur) : '0:00');
      if (!seeking) {
        const p = dur ? Math.max(0, Math.min(1, cur / dur)) : 0;
        seek.value = String(Math.round(p * 1000));
        seek.style.setProperty('--p', (p * 100).toFixed(1) + '%');
      }
      const muted = v.muted || v.volume === 0;
      muteBtn.innerHTML = muted ? ICON_MUTE : ICON_VOL;
      muteBtn.setAttribute('aria-label', muted ? 'Включить звук' : 'Выключить звук');
      const vp = muted ? 0 : Math.round(v.volume * 100);
      vol.value = String(vp);
      vol.style.setProperty('--p', vp + '%');
      hintEl.hidden = !openSide;
      const fs = document.fullscreenElement === stage || stage.classList.contains('player-fs');
      fsBtn.classList.toggle('is-fs', fs);
      fsBtn.setAttribute('aria-label', fs ? 'Выйти из полноэкранного режима' : 'На весь экран');
      fsBtn.title = fs ? 'Выйти из полноэкранного режима' : 'На весь экран';
    }

    function togglePlay() {
      const v = activeVideo();
      if (!v) return;
      const dur = isFinite(v.duration) && v.duration > 0 ? v.duration : 0;
      if (v.ended || (dur && v.paused && v.currentTime >= dur - 0.06)) { try { v.currentTime = 0; } catch (e) { /* ignore */ } }
      if (v.paused) {
        const p = v.play();
        if (p && p.catch) p.catch(() => {});
      } else {
        try { v.pause(); } catch (e) { /* ignore */ }
      }
      syncControls();
    }

    async function toggleFullscreen() {
      try {
        // выход из «своего» фуллскрина (Tauri-окно) или нативного HTML-фуллскрина
        if (stage.classList.contains('player-fs')) { exitPlayerFsGlobal(); syncControls(); return; }
        if (document.fullscreenElement === stage) { await document.exitFullscreen(); syncControls(); return; }
        // основной путь в приложении: разворачиваем окно Tauri + stage поверх всего окна (клики POV работают)
        const win = (window.__TAURI__ && window.__TAURI__.window && window.__TAURI__.window.getCurrentWindow)
          ? window.__TAURI__.window.getCurrentWindow() : null;
        if (win && typeof win.setFullscreen === 'function') {
          if (playerFs) exitPlayerFsGlobal();
          enterPlayerFs(stage, win);
          await win.setFullscreen(true);
          syncControls();
          return;
        }
        // запасной путь (браузер/мок): нативный Fullscreen API
        if (stage.requestFullscreen) await stage.requestFullscreen();
      } catch (e) {
        // если Tauri-фуллскрин не сработал — возвращаем stage на место и пробуем HTML Fullscreen API
        if (stage.classList.contains('player-fs')) {
          exitPlayerFsGlobal();
          try { if (stage.requestFullscreen) await stage.requestFullscreen(); } catch (e2) { /* ignore */ }
        }
      }
      setTimeout(syncControls, 80);
    }

    function open(side) {
      if (!hasPov || !zoom || !zvid || openSide || destroyed) return;
      const file = cfg[side];
      if (!file) return;
      const rect = povRect(cfg.layout, side);
      const t0 = main.currentTime || 0;
      const wasPlaying = !main.paused && !main.ended;
      const muted = main.muted, vlm = main.volume, rate = main.playbackRate || 1;
      openSide = side;
      activePovViewer = api;
      zoom.dataset.side = side;
      const nm = side === 'pov1' ? (cfg.pov1Name || 'Игрок') : (cfg.pov2Name || 'Противник');
      chip.textContent = (side === 'pov1' ? 'POV 1 · ' : 'POV 2 · ') + nm;
      deadSub.textContent = cfg.pov2Name || 'жертва кила';
      zoom.classList.remove('dead', 'closing');
      zoom.classList.add('open');
      tile.classList.remove('expanded');
      tile.style.transition = 'none';
      tile.style.left = rect.left + '%';
      tile.style.top = rect.top + '%';
      tile.style.width = rect.width + '%';
      tile.style.height = rect.height + '%';
      tile.style.borderRadius = '18px';
      void tile.offsetWidth;
      try { zvid.pause(); } catch (e) { /* ignore */ }
      zvid.removeAttribute('src');
      try { zvid.load(); } catch (e) { /* ignore */ }
      zvid.muted = muted;
      zvid.volume = vlm;
      zvid.defaultPlaybackRate = rate;
      zvid.playbackRate = rate;
      const onMeta = () => {
        zvid.removeEventListener('loadedmetadata', onMeta);
        try {
          const d = isFinite(zvid.duration) && zvid.duration > 0 ? zvid.duration : t0;
          zvid.currentTime = Math.min(t0, Math.max(0, d - 0.04));
        } catch (e) { /* ignore */ }
        setDead();
        if (wasPlaying && openSide === side) { const p = zvid.play(); if (p && p.catch) p.catch(() => {}); }
        syncControls();
      };
      zvid.addEventListener('loadedmetadata', onMeta);
      zvid.src = clipUrl(cfg.slug, file);
      try { zvid.load(); } catch (e) { /* ignore */ }
      try { main.pause(); } catch (e) { /* ignore */ }
      requestAnimationFrame(() => requestAnimationFrame(() => {
        if (openSide !== side) return;
        tile.style.transition = '';
        tile.classList.add('expanded');
        tile.style.left = '0%';
        tile.style.top = '0%';
        tile.style.width = '100%';
        tile.style.height = '100%';
        tile.style.borderRadius = '0px';
      }));
      syncControls();
    }

    function close() {
      if (!openSide || !zvid) return;
      const side = openSide;
      const t = zvid.currentTime || 0;
      const playing = !zvid.paused && !zvid.ended;
      const muted = zvid.muted, vlm = zvid.volume, rate = zvid.playbackRate || 1;
      openSide = '';
      if (activePovViewer === api) activePovViewer = null;
      zoom.classList.remove('open', 'dead');
      zoom.classList.add('closing');
      tile.classList.remove('expanded');
      const rect = povRect(cfg.layout, side);
      tile.style.left = rect.left + '%';
      tile.style.top = rect.top + '%';
      tile.style.width = rect.width + '%';
      tile.style.height = rect.height + '%';
      tile.style.borderRadius = '18px';
      clearTimeout(hideTimer);
      hideTimer = setTimeout(() => {
        if (openSide || destroyed) return;
        zoom.classList.remove('closing');
        try { zvid.pause(); } catch (e) { /* ignore */ }
      }, 540);
      try {
        main.muted = muted;
        main.volume = vlm;
        main.defaultPlaybackRate = rate;
        main.playbackRate = rate;
        const d = isFinite(main.duration) && main.duration > 0 ? main.duration : t;
        main.currentTime = Math.min(t, Math.max(0, d - 0.04));
      } catch (e) { /* ignore */ }
      if (playing) { const p = main.play(); if (p && p.catch) p.catch(() => {}); }
      syncControls();
    }

    // ---- события ----
    ctl.addEventListener('click', e => e.stopPropagation());
    ctl.addEventListener('pointerdown', e => e.stopPropagation());
    playBtn.addEventListener('click', e => { e.preventDefault(); togglePlay(); });
    muteBtn.addEventListener('click', e => {
      e.preventDefault();
      const v = activeVideo();
      if (!v) return;
      v.muted = !v.muted;
      if (!v.muted && v.volume === 0) v.volume = 0.7;
      syncControls();
    });
    vol.addEventListener('input', () => {
      const v = activeVideo();
      if (!v) return;
      const val = Math.max(0, Math.min(1, Number(vol.value) / 100));
      v.volume = val;
      v.muted = val <= 0.001;
      syncControls();
    });
    seek.addEventListener('pointerdown', () => { seeking = true; });
    const applySeek = () => {
      const v = activeVideo();
      if (!v) return;
      const dur = isFinite(v.duration) && v.duration > 0 ? v.duration : 0;
      if (!dur) return;
      const k = Number(seek.value) / 1000;
      const t = k * dur;
      try { v.currentTime = t; } catch (e) { /* ignore */ }
      seek.style.setProperty('--p', (k * 100).toFixed(1) + '%');
      timeEl.textContent = fmtClock(t) + ' / ' + fmtClock(dur);
    };
    seek.addEventListener('input', applySeek);
    const endSeek = () => { if (!seeking) return; seeking = false; applySeek(); syncControls(); };
    seek.addEventListener('change', endSeek);
    seek.addEventListener('pointerup', endSeek);
    seek.addEventListener('pointercancel', () => { seeking = false; syncControls(); });
    fsBtn.addEventListener('click', e => { e.preventDefault(); toggleFullscreen(); });

    const onMainClick = () => { if (!openSide) togglePlay(); };
    main.addEventListener('click', onMainClick);
    const wire = v => {
      ['timeupdate', 'durationchange', 'loadedmetadata', 'play', 'pause', 'ended', 'volumechange', 'seeked'].forEach(ev => {
        v.addEventListener(ev, () => { if (v === activeVideo()) syncControls(); });
      });
      v.addEventListener('timeupdate', setDead);
      v.addEventListener('seeked', setDead);
    };
    wire(main);
    if (zvid) wire(zvid);
    main.addEventListener('play', () => pauseOtherGridVideos(main));
    if (zvid) zvid.addEventListener('play', () => pauseOtherGridVideos(zvid));

    if (spots) {
      spots.addEventListener('click', e => {
        const b = e.target.closest('.pov-spot');
        if (!b) return;
        e.preventDefault();
        e.stopPropagation();
        open(b.dataset.side);
      });
    }
    if (hit) hit.addEventListener('click', e => { e.preventDefault(); e.stopPropagation(); close(); });
    if (zoom) {
      zoom.addEventListener('keydown', e => {
        if (e.key === 'Escape' && openSide && !document.fullscreenElement && !stage.classList.contains('player-fs')) {
          e.preventDefault(); e.stopPropagation(); close();
        }
      });
    }
    const onFsChange = () => { if (openSide) hintEl.hidden = false; syncControls(); };
    document.addEventListener('fullscreenchange', onFsChange);
    stage.addEventListener('playerfschange', onFsChange);

    const api = {
      open: side => { if (hasPov) open(side); },
      close: () => { if (openSide) close(); },
      isOpen: () => !!openSide,
      side: () => openSide,
      main, zoom, stage,
      destroy() {
        destroyed = true;
        clearTimeout(hideTimer);
        if (activePovViewer === api) activePovViewer = null;
        document.removeEventListener('fullscreenchange', onFsChange);
        stage.removeEventListener('playerfschange', onFsChange);
        if (playerFs && playerFs.stage === stage) exitPlayerFsGlobal();
        if (document.fullscreenElement === stage) { try { document.exitFullscreen(); } catch (e) { /* ignore */ } }
        try { main.pause(); main.removeAttribute('src'); main.load(); } catch (e) { /* ignore */ }
        if (zvid) { try { zvid.pause(); zvid.removeAttribute('src'); zvid.load(); } catch (e) { /* ignore */ } }
        openSide = '';
        if (spots) spots.remove();
        if (zoom) zoom.remove();
        ctl.remove();
        stage.classList.remove('has-pov');
        if (stage._player === api) stage._player = null;
      }
    };
    stage._player = api;
    syncControls();
    return api;
  }

  function openClip(h, c) {
    if (!h || !c) return;
    if (S.clipViewer) { try { S.clipViewer.destroy(); } catch (e) { /* ignore */ } S.clipViewer = null; }
    S.clipInfo = c;
    const slug = c.slug || (h.cut && h.cut.slug) || '';
    const pd = clipPovData(slug, c);
    S.clipPovData = pd;
    const kb = $('cmKind');
    kb.className = 'kb' + kindCls(h.kind);
    kb.textContent = KIND_RU[h.kind] || h.kind;
    $('cmTitle').textContent = h.player + ' · раунд ' + h.round;
    const notes = [];
    if (c.duration) notes.push(Number(c.duration).toFixed(1) + ' с');
    if (c.size_mb) notes.push(fmtMB(Number(c.size_mb)));
    if (h.cut_seconds > 0.05) notes.push('склейка −' + h.cut_seconds.toFixed(1) + ' с');
    $('cmSub').textContent = notes.join(' · ');
    const stage = $('cmStage');
    stage.className = 'pov-stage';
    stage.innerHTML = '<div class="pov-canvas"><video id="cmVideo" playsinline preload="metadata"></video></div>';
    document.querySelectorAll('#clipGrid video').forEach(x => { try { x.pause(); } catch (e) { /* ignore */ } });
    const v = $('cmVideo');
    v.src = clipUrl(slug, c.file);
    const hasPov = !!(pd && (pd.pov1 || pd.pov2));
    S.clipViewer = attachPovViewer(stage, hasPov ? {
      slug: pd.slug, pov1: pd.pov1, pov2: pd.pov2, pov1Name: pd.pov1Name, pov2Name: pd.pov2Name,
      layout: pd.layout, deadAt: pd.deadAt
    } : null);
    const note = $('cmPovNote');
    note.hidden = !hasPov;
    note.innerHTML = hasPov ? '<b>2 POV</b> · клик по окну POV разворачивает его на весь плеер, повторный клик по видео или <b>Esc</b> возвращает оба. Кнопка <b>⛶</b> — свой плеер на весь экран, переключение POV работает и там.' : '';
    $('clipModal').hidden = false;
    syncBodyModal();
    const pr = v.play();
    if (pr && pr.catch) pr.catch(() => {});
    setTimeout(() => { try { $('cmClose').focus(); } catch (e) { /* ignore */ } }, 40);
  }
  function closeClip() {
    if (S.clipViewer) { try { S.clipViewer.destroy(); } catch (e) { /* ignore */ } S.clipViewer = null; }
    const v = $('cmVideo');
    if (v) { try { v.pause(); } catch (e) { /* ignore */ } v.removeAttribute('src'); try { v.load(); } catch (e) { /* ignore */ } }
    const stage = $('cmStage');
    if (stage) { stage.innerHTML = ''; stage.className = 'pov-stage'; }
    const note = $('cmPovNote');
    if (note) { note.hidden = true; note.innerHTML = ''; }
    $('clipModal').hidden = true;
    S.clipInfo = null;
    S.clipPovData = null;
    syncBodyModal();
  }
  /* ---------------- single moment cut settings ---------------- */
  function singleOpponent(h) {
    if (!h) return null;
    if (h.kind === 'FUNNY') {
      const a = h.funny && h.funny.attacker;
      return (a && String(a).trim()) ? { name: String(a).trim(), reason: 'убийца' } : null;
    }
    const kills = (h.kills || []).slice().sort((a, b) => (Number(a.tick) || 0) - (Number(b.tick) || 0));
    if (!kills.length) return null;
    const last = kills[kills.length - 1];
    const name = String(last.victim || '').trim();
    if (!name || name.toLowerCase() === String(h.player || '').trim().toLowerCase()) return null;
    return { name, reason: kills.length > 1 ? 'жертва последнего кила' : 'жертва кила' };
  }
  function modalCutIs2Pov(prev) {
    if (!prev) return false;
    if (prev.is_2pov || prev.pov2_file) return true;
    return /_2pov\.mp4$/i.test(String(prev.file || ''));
  }
  function povTargetsFor(h) {
    if (!h) return [];
    if (h.kind === 'FUNNY') {
      const opp = singleOpponent(h);
      return opp ? [{ name: opp.name, reason: 'убийца' }] : [];
    }
    const kills = (h.kills || []).slice().sort((a, b) => (Number(a.tick) || 0) - (Number(b.tick) || 0));
    const seen = new Set();
    const me = String(h.player || '').trim().toLowerCase();
    const out = [];
    for (const k of kills) {
      const name = String(k.victim || '').trim();
      const nl = name.toLowerCase();
      if (!name || nl === me || seen.has(nl)) continue;
      seen.add(nl);
      out.push({ name, reason: `жертва ${out.length + 1}-го кила` });
    }
    if (out.length === 1) out[0].reason = kills.length > 1 ? 'жертва последнего кила' : 'жертва кила';
    return out;
  }
  function openSingleCutModal(ctx) {
    if (!ctx || !ctx.h) return;
    if (S.job && S.job.state === 'running') { toast('Идёт нарезка — дождись окончания', true); return; }
    if (S.step === 'busy') { toast('Анализирую демку — секунду…'); return; }
    const h = ctx.h;
    const prev = ctx.recut
      ? (ctx.cut || h.cut || (ctx.mode === 'upload' ? cutClipInfo(h.id) : null) || null)
      : null;
    const prevIs2 = modalCutIs2Pov(prev);
    S.singleCtx = { ...ctx, recut: !!prev, prevIs2 };
    const targets = povTargetsFor(h);
    S.singleOpts = {
      // при перерезании с соперниками сразу предлагаем 2 POV (старый клип мог быть без него)
      twoPov: targets.length ? (prev ? true : !!S.twoPov) : false,
      silent: !!S.silent,
      fx: !!S.fx,
      killfeed: S.killfeed !== false,
      quality: S.quality || (S.status && S.status.default_quality) || 'hevc26'
    };
    $('scTitle').textContent = prev ? 'Перерезать момент' : 'Нарезка одного момента';
    $('scMeta').textContent = prev
      ? `Клип уже нарезан${prevIs2 ? ' (2 POV)' : ' (без 2 POV)'} — старый файл заменится новым`
      : 'Настройки только для этого клипа';
    $('scGoTxt').textContent = prev ? 'Перерезать' : 'Нарезать';
    const tags = (h.tags || []).filter(t => t !== 'FUNNY DEATH').map(tagRu).join(' · ');
    $('scMoment').innerHTML = `<span class="k${kindCls(h.kind)}">${esc(KIND_RU[h.kind] || h.kind)}</span>` +
      `<span class="who">${esc(h.player || '?')}</span><span class="rnd">R${h.round || '?'}</span>` +
      `<span class="tagline">${tags ? esc(tags) : '—'}</span><span class="dur">${Number(h.duration || 0).toFixed(1)} с</span>`;
    $('scQuality').innerHTML = (S.status.qualities || []).map(q => `<option value="${esc(q.key)}">${esc(q.label)}</option>`).join('');
    $('scQuality').value = S.singleOpts.quality;
    $('scPovHint').textContent = !targets.length
      ? 'Для этого момента второй POV не найдётся — запишется только POV игрока'
      : targets.length > 1
        ? `Правый POV переключается по килам: ${targets.map(t => t.name).join(' → ')}`
        : `Второй POV: ${targets[0].name} · ${targets[0].reason}`;
    updateSingleCutModal();
    $('singleCutModal').hidden = false;
    syncBodyModal();
    setTimeout(() => { try { $('scGo').focus(); } catch (e) { /* ignore */ } }, 40);
  }
  function updateSingleCutModal() {
    const ctx = S.singleCtx, o = S.singleOpts;
    if (!ctx || !o) return;
    const h = ctx.h, targets = povTargetsFor(h);
    if (!targets.length) o.twoPov = false;
    const setSw = (id, txtId, on, label) => {
      const b = $(id), t = $(txtId);
      if (b) {
        b.setAttribute('aria-pressed', on ? 'true' : 'false');
        if (id === 'scTwoPov') b.setAttribute('aria-disabled', targets.length ? 'false' : 'true');
      }
      if (t) t.textContent = label;
    };
    setSw('scTwoPov', 'scTwoPovTxt', o.twoPov, o.twoPov ? '2 POV: вкл' : '2 POV: выкл');
    setSw('scSilent', 'scSilentTxt', o.silent, o.silent ? 'Тихая: вкл' : 'Тихая: выкл');
    setSw('scFx', 'scFxTxt', o.fx, o.fx ? 'Эффекты: вкл' : 'Эффекты: выкл');
    setSw('scKillfeed', 'scKillfeedTxt', o.killfeed !== false, o.killfeed !== false ? 'Киллфид: вкл' : 'Киллфид: выкл');
    const q = (S.status.qualities || []).find(x => x.key === o.quality);
    const parts = [`<b>POV игрока:</b> ${esc(h.player || 'игрок')}`];
    if (o.twoPov && targets.length) {
      if (targets.length > 1) parts.push(`<b>+ 2 POV:</b> ${esc(targets.map(t => t.name).join(' → '))} (переключение по килам)`);
      else parts.push(`<b>+ 2 POV:</b> ${esc(targets[0].name)} (${esc(targets[0].reason)})`);
    }
    parts.push(o.silent ? '<b>тихая запись</b>' : 'обычная запись (CS2 виден)');
    parts.push(o.fx ? '<b>эффекты</b> (Headshot / мультикилы + вспышка)' : 'без эффектов');
    parts.push(o.killfeed !== false ? '<b>киллфид</b> (ник + уровень FACEIT)' : 'без киллфида');
    parts.push(esc(q ? q.label : o.quality));
    if (ctx.recut) parts.push('<b>старый клип заменится</b>');
    $('scNote').innerHTML = 'Будет записано: ' + parts.join(' · ');
  }
  function closeSingleCutModal() {
    $('singleCutModal').hidden = true;
    S.singleCtx = null;
    syncBodyModal();
  }
  function confirmSingleCut() {
    const ctx = S.singleCtx, opts = S.singleOpts ? { ...S.singleOpts } : null;
    if (!ctx || !opts) return;
    closeSingleCutModal();
    if (ctx.mode === 'base') startBaseCut(ctx.demo, ctx.h, ctx.btn, opts);
    else startSingleCut(ctx.h, ctx.btn, false, opts);
  }
  function setupSingleCutModal() {
    $('scClose').addEventListener('click', closeSingleCutModal);
    $('scCancel').addEventListener('click', closeSingleCutModal);
    $('scBack').addEventListener('click', closeSingleCutModal);
    $('scTwoPov').addEventListener('click', () => {
      if (!S.singleCtx || !povTargetsFor(S.singleCtx.h).length) return;
      S.singleOpts.twoPov = !S.singleOpts.twoPov;
      updateSingleCutModal();
    });
    $('scSilent').addEventListener('click', () => { if (!S.singleOpts) return; S.singleOpts.silent = !S.singleOpts.silent; updateSingleCutModal(); });
    $('scFx').addEventListener('click', () => { if (!S.singleOpts) return; S.singleOpts.fx = !S.singleOpts.fx; updateSingleCutModal(); });
    $('scKillfeed').addEventListener('click', () => { if (!S.singleOpts) return; S.singleOpts.killfeed = !S.singleOpts.killfeed; updateSingleCutModal(); });
    $('scQuality').addEventListener('change', e => { if (!S.singleOpts) return; S.singleOpts.quality = e.target.value; updateSingleCutModal(); });
    $('scGo').addEventListener('click', confirmSingleCut);
  }

  async function startSingleCut(h, btn, fromBase, opts) {
    if (!S.info || !S.upload || !h) return;
    if (S.job && S.job.state === 'running') { toast('Идёт нарезка — дождись окончания', true); return; }
    const o = opts || { twoPov: !!S.twoPov, silent: !!S.silent, fx: !!S.fx, killfeed: S.killfeed !== false, quality: S.quality };
    const quality = o.quality || S.quality || 'hevc26';
    S.cameFromBase = !!fromBase;
    const old = btn ? btn.textContent : '';
    if (btn) { btn.disabled = true; btn.textContent = 'Запускаю…'; }
    const cats = [...new Set([h.category, ...(h.reasons || [])].filter(Boolean))];
    const q = (S.status.qualities || []).find(x => x.key === quality);
    try {
      const ids = ((S.info && S.info.meta && S.info.meta.players) || []).map(p => p.steamid);
      await ensureFaceitForCut(ids);
      closeClip(); closeMoments(); releaseAllMedia();
      const r = await invoke('start_job', { uploadId: S.upload.id, players: [h.steamid], categories: cats, quality, highlightIds: [h.id], twoPov: !!o.twoPov, silent: !!o.silent, effects: !!o.fx, killfeed: o.killfeed !== false, faceit: faceitPayload(ids) });
      S.singleMode = true;
      S.job = { state: 'running', frac: 0, stage: 'prepare', message: 'Готовлю нарезку…', log: [], done_clips: [], results: [], total_clips: r.total_clips || 1, started: Date.now() / 1000, slug: S.info.slug, quality, quality_label: q ? q.label : '', single: true };
      S._progSeen = null;
      showStep('progress'); renderProgress(S.job); pollJob();
    } catch (e) {
      if (btn) { btn.disabled = false; btn.textContent = old || 'Нарезать'; }
      toast(String(e), true);
    }
  }
  function handleRowAction(e) {
    const vb = e.target.closest('[data-view-hid]');
    if (vb) {
      const h = findHighlight(vb.dataset.viewHid), c = cutClipInfo(vb.dataset.viewHid);
      if (h && c) openClip(h, c); else toast('Клип не найден в библиотеке', true);
      return;
    }
    const rb = e.target.closest('[data-recut-hid]');
    if (rb) {
      const h = findHighlight(rb.dataset.recutHid);
      if (h) openSingleCutModal({ mode: 'upload', h, btn: rb, recut: true, cut: cutClipInfo(h.id) });
      return;
    }
    const cb = e.target.closest('[data-cut-hid]');
    if (cb) {
      const h = findHighlight(cb.dataset.cutHid);
      if (h) openSingleCutModal({ mode: 'upload', h, btn: cb });
    }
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
  $('btnAnother').addEventListener('click', resetAll);
  $('btnOpenOut').addEventListener('click', () => invoke('open_folder', { slug: null }).catch(e => toast(String(e), true)));

  $('btnStart').addEventListener('click', async () => {
    const list = filterHighlights();
    if (!list.length) return;
    const players = [...S.selectedPlayers];
    const categories = [...S.selectedCats];
    $('btnStart').disabled = true;
    S.singleMode = false;
    const q = (S.status.qualities || []).find(x => x.key === S.quality);
    try {
      const ids = ((S.info && S.info.meta && S.info.meta.players) || []).map(p => p.steamid);
      await ensureFaceitForCut(ids);
      releaseAllMedia();
      const r = await invoke('start_job', { uploadId: S.upload.id, players, categories, quality: S.quality, twoPov: S.twoPov, silent: S.silent, effects: S.fx, killfeed: S.killfeed !== false, faceit: faceitPayload(ids) });
      S.job = { state: 'running', frac: 0, stage: 'prepare', message: 'Готовлю нарезку…', log: [], done_clips: [], results: [], total_clips: r.total_clips, started: Date.now() / 1000, slug: S.info.slug, quality: S.quality, quality_label: q ? q.label : '' };
      S._progSeen = null;
      showStep('progress'); renderProgress(S.job); pollJob();
    } catch (e) {
      $('btnStart').disabled = false;
      refreshSelection();
      toast(String(e), true);
    }
  });

  /* ---------------- step 3: progress ---------------- */
  function stopPolling() { if (S.pollTimer) { clearTimeout(S.pollTimer); S.pollTimer = null; } }
  function pollJob() {
    stopPolling();
    S.pollTimer = setTimeout(async () => {
      try {
        const job = await invoke('get_job');
        if (job) {
          S.job = job;
          const onProgress = S.view === 'cut' && S.step === 'progress';
          if (onProgress || job.state === 'running') renderProgress(job);
          if (job.state === 'done') {
            stopPolling();
            updateJobPill(job);
            // если пользователь ушёл на другую вкладку — не перекидываем насильно, но готовим «Готово»
            renderDone(job, { keepView: !onProgress });
            loadLibrary();
            loadMoments();
            return;
          }
          if (job.state === 'error') {
            stopPolling();
            updateJobPill(job);
            const b = $('btnStart'); if (b) b.disabled = false;
            updateRail();
            if (!onProgress) toast('Нарезка остановилась с ошибкой — открой шаг 03, чтобы посмотреть', true);
            return;
          }
        }
      } catch (e) { /* приложение могло потерять состояние — просто пробуем ещё раз */ }
      if (S.job && S.job.state === 'running') pollJob();
    }, 700);
  }

  function renderProgress(job) {
    const running = job.state === 'running';
    let pct = Math.floor((job.frac || 0) * 100);
    if (running || job.state === 'error') pct = Math.min(99, pct);
    $('pPct').textContent = pct;
    const segs = $('segbar').children;
    const lit = Math.round(Math.max(0, Math.min(1, job.frac || 0)) * segs.length);
    for (let i = 0; i < segs.length; i++) segs[i].className = i < lit ? (i > 28 ? 'on c' : 'on') : '';
    $('pStage').textContent = STAGE_RU[job.stage] || job.stage || '';
    $('pMsg').textContent = job.message || '';
    const totalTxt = job.total_clips ? plural(job.total_clips, 'клип', 'клипа', 'клипов') : '';
    $('pSub').textContent = [totalTxt, job.quality_label || ''].filter(Boolean).join(' · ');
    const now = job.finished || Date.now() / 1000;
    $('pTime').textContent = fmtClock(now - (job.started || now));
    const done = job.done_clips || [];
    $('pDoneCnt').textContent = done.length + ' / ' + (job.total_clips || 0);
    // Перерисовываем списки только при изменении содержимого; анимация появления — только у новых строк
    const jobKey = String(job.slug || '') + '|' + (job.single ? 'single' : 'bulk');
    if (!S._progSeen || S._progSeen.key !== jobKey) S._progSeen = { key: jobKey, done: new Set(), log: new Set() };
    const seen = S._progSeen;
    const doneSig = done.join('\u0001');
    if ($('pDone').dataset.sig !== doneSig) {
      $('pDone').dataset.sig = doneSig;
      $('pDone').innerHTML = done.length
        ? done.map(d => {
            const k = String(d);
            const isNew = !seen.done.has(k);
            seen.done.add(k);
            return `<div class="drow${isNew ? ' new' : ''}"><i>✓</i><span>${esc(d)}</span></div>`;
          }).join('')
        : '<div class="drow muted"><span>Первый клип появится после записи и кодирования</span></div>';
    }
    const log = (job.log || []).slice(-40).reverse().slice(0, 12);
    const logSig = log.map(l => `${l.t}\u0002${l.msg}`).join('\u0001');
    if ($('pLog').dataset.sig !== logSig) {
      $('pLog').dataset.sig = logSig;
      $('pLog').innerHTML = log.map(l => {
        const k = `${l.t}\u0002${l.msg}`;
        const isNew = !seen.log.has(k);
        seen.log.add(k);
        return `<div${isNew ? ' class="new"' : ''}><b>${Number(l.t).toFixed(1)}с</b>${esc(l.msg)}</div>`;
      }).join('') || '<div>…</div>';
    }
    const live = $('liveBadge'), pc = $('pcardBig');
    live.classList.toggle('done', job.state === 'done');
    live.classList.toggle('error', job.state === 'error');
    $('liveText').textContent = running ? 'ON AIR' : job.state === 'error' ? 'ERROR' : 'DONE';
    pc.classList.toggle('error', job.state === 'error');
    const errBox = $('progError');
    if (job.state === 'error') {
      errBox.hidden = false;
      const em = String(job.error || 'неизвестная');
      let hint = '. Чаще всего это значит, что CS2 или FACEIT Anti-Cheat были открыты — закрой их и попробуй снова.';
      if (/steam/i.test(em)) hint = '. Запусти Steam и попробуй снова.';
      else if (/faceit/i.test(em)) hint = '. Закрой FACEIT Anti-Cheat и попробуй снова.';
      else if (/CS2 уже запущен/i.test(em)) hint = '. Закрой CS2 и попробуй снова.';
      $('progErrorText').textContent = 'Ошибка: ' + em + hint;
    } else {
      errBox.hidden = true;
    }
    updateJobPill(job);
  }
  $('btnRetry').addEventListener('click', () => {
    if (S.job && S.job.state === 'running') { toast('Нарезка ещё идёт', true); return; }
    stopPolling();
    S.job = null;
    showStep('setup');
    if (S.info) renderSetup();
  });

  /* ---------------- step 4: done ---------------- */
  function burstConfetti() {
    const box = $('confetti'); box.innerHTML = '';
    for (let i = 0; i < 60; i++) {
      const d = document.createElement('i');
      d.style.left = (Math.random() * 100) + '%';
      d.style.background = CONFETTI_COLORS[i % CONFETTI_COLORS.length];
      d.style.animationDuration = (1.6 + Math.random() * 1.3) + 's';
      d.style.animationDelay = (Math.random() * .25) + 's';
      box.appendChild(d);
    }
    setTimeout(() => { box.innerHTML = ''; }, 3400);
  }

  function renderDone(job, opts) {
    stopPolling();
    const keepView = !!(opts && opts.keepView);
    const ok = (job.results || []).filter(r => r.status !== 'error' && r.file);
    const bad = (job.results || []).filter(r => r.status === 'error' || !r.file);
    const totalMB = ok.reduce((a, r) => a + (r.size_mb || 0), 0);
    const elapsed = (job.finished || Date.now() / 1000) - (job.started || Date.now() / 1000);
    // какие моменты этой демки уже нарезаны (для кнопок «Смотреть» в списке моментов)
    for (const r of ok) S.cutIndex[r.id] = { slug: job.slug, file: r.file, duration: r.duration, size_mb: r.size_mb, player: r.player, round: r.round, kind: r.kind, pov1_file: r.pov1_file, pov2_file: r.pov2_file, pov2_player: r.pov2_player, duel_layout: r.duel_layout, duel_dead_at: r.duel_dead_at };
    $('doneTitle').textContent = 'Готово! ' + plural(ok.length, 'клип', 'клипа', 'клипов');
    $('doneSub').textContent = (job.match && job.match.map ? job.match.map + ' · ' : '') + fmtMB(totalMB) + ' · заняло ' + fmtClock(elapsed) +
      (bad.length ? ' · не вышло: ' + bad.length : '') + ' · папка ' + (S.status ? S.status.out_dir : '') + '\\' + job.slug;
    $('doneFolder').onclick = () => invoke('open_folder', { slug: job.slug }).catch(e => toast(String(e), true));
    $('doneLibrary').onclick = () => { resetAll(); showView('library'); };
    $('doneAgain').onclick = () => { resetAll(); };
    const doneBack = $('doneBack');
    doneBack.hidden = !S.singleMode;
    doneBack.textContent = S.cameFromBase ? '← К моментам' : '← К игрокам';
    doneBack.onclick = async () => {
      if (!(S.job && S.job.state === 'done')) return;
      if (S.cameFromBase) {
        showView('moments');
        loadMoments();
      } else {
        showStep('setup');
        if (S.info) renderSetup();
      }
    };
    destroyDonePlayers();
    $('clipGrid').classList.toggle('single', !!S.singleMode);
    const outDir = S.status ? S.status.out_dir : '';
    $('clipGrid').innerHTML = ok.map((r, i) => {
      const fullPath = outDir + '\\' + job.slug + '\\' + String(r.file).replace(/\//g, '\\');
      const src = TAURI.core.convertFileSrc(fullPath);
      const dur = r.duration ? Number(r.duration).toFixed(1) : '?';
      const notes = [];
      const pd = clipPovData(job.slug, r);
      const hasPov = !!(pd && (pd.pov1 || pd.pov2));
      if (/_2pov\.mp4$/i.test(String(r.file || ''))) notes.push(hasPov ? '2 POV · клик по окну — развернуть' : '2 POV');
      notes.push(`${dur} с`, fmtMB(r.size_mb || 0));
      if (r.cut_seconds > 0.05) notes.push('склейка −' + Number(r.cut_seconds).toFixed(1) + ' с');
      const warn = r.status === 'warn';
      const stageAttrs = hasPov
        ? ` data-pov-slug="${esc(pd.slug)}" data-pov1="${esc(pd.pov1)}" data-pov2="${esc(pd.pov2)}" data-pov1-name="${esc(pd.pov1Name)}" data-pov2-name="${esc(pd.pov2Name)}" data-pov-layout="${esc(pd.layout)}" data-pov-dead-at="${pd.deadAt > 0 ? pd.deadAt : ''}"`
        : '';
      return `<article class="clip" style="--i:${i}">` +
        `<div class="clip-media"><span class="kb${kindCls(r.kind)}">${esc(KIND_RU[r.kind] || r.kind)}</span>` +
        `<div class="pov-stage"${stageAttrs}><div class="pov-canvas"><video src="${esc(src)}" preload="metadata" playsinline></video></div></div></div>` +
        `<div class="cm"><div class="t"><span class="who">${esc(r.player)}</span><span class="rnd">· R${r.round}</span></div>` +
        `<div class="s${warn ? ' warn' : ''}">${esc(notes.join(' · '))}${warn ? ' · длина чуть отличается' : ''}</div></div></article>`;
    }).join('') || '<div class="empty" style="grid-column:1/-1"><b>Клипы не получились</b><span>Попробуй ещё раз — проверь, что CS2 и FACEIT AC закрыты.</span></div>';
    // подключаем кастомный плеер (и клик-разворачивание POV) во все карточки «Готово»
    $('clipGrid').querySelectorAll('.pov-stage').forEach(st => {
      const hasPov = !!st.dataset.povSlug;
      const cfg = hasPov ? {
        slug: st.dataset.povSlug || '', pov1: st.dataset.pov1 || '', pov2: st.dataset.pov2 || '',
        pov1Name: st.dataset.pov1Name || '', pov2Name: st.dataset.pov2Name || '',
        layout: st.dataset.povLayout || 'legacy', deadAt: Number(st.dataset.povDeadAt) || 0
      } : null;
      attachPovViewer(st, cfg);
    });
    if (keepView) {
      // нарезка завершилась, пока пользователь на другой вкладке: готовим экран «Готово», но не уводим с вкладки
      S.step = 'done';
      updateRail();
      toast('Нарезка готова: ' + plural(ok.length, 'клип', 'клипа', 'клипов') + ' — открой вкладку «Готово»');
    } else {
      showStep('done');
      if (ok.length) burstConfetti();
      toast('Нарезка готова: ' + plural(ok.length, 'клип', 'клипа', 'клипов'));
    }
  }

  function resetAll() {
    stopPolling();
    clearInterval(S.busyTimer); S.busyTimer = null;
    S.upload = null; S.info = null; S.job = null;
    S.selectedPlayers = new Set(); S.selectedCats = new Set();
    S.faceit = {}; S.faceitFor = null; S.faceitState = 'idle'; S.faceitReq++;
    S.cutIndex = {}; S.singleMode = false; S.cameFromBase = false;
    closeClip(); closeMoments();
    destroyDonePlayers();
    applyFaceitSwitch();
    S.step = 'drop';
    $('clipGrid').innerHTML = '';
    $('clipGrid').classList.remove('single');
    $('doneBack').hidden = true;
    showStep('drop');
  }

  /* ---------------- modals sync / output folder ---------------- */
  function syncBodyModal() {
    const anyOpen = !$('clipModal').hidden || !$('momentsModal').hidden || !$('outDirModal').hidden || !$('singleCutModal').hidden || !$('settingsModal').hidden;
    document.body.classList.toggle('modal-open', anyOpen);
  }

  /* ---------------- settings ---------------- */
  function renderSettings() {
    if (!$('settingsModal')) return;
    const gpuOk = !!(S.gpu && S.gpu.available);
    const setSw = (id, txtId, on, label, disabled) => {
      const b = $(id), t = $(txtId);
      if (!b) return;
      b.setAttribute('aria-pressed', on ? 'true' : 'false');
      if (disabled) b.setAttribute('aria-disabled', 'true'); else b.removeAttribute('aria-disabled');
      if (t) t.textContent = label;
    };
    const gpuOn = !!(S.accel.gpu_encode && gpuOk);
    setSw('setGpu', 'setGpuTxt', gpuOn, gpuOk ? (gpuOn ? 'GPU: вкл' : 'GPU: выкл') : 'GPU: недоступно', !gpuOk);
    $('setGpuInfo').textContent = gpuOk
      ? `Найден ${S.gpu.label}: финальные клипы кодируются на видеокарте. При ошибке — автоматический откат на CPU x265/x264.`
      : 'Аппаратный кодек (NVENC / AMD AMF / Intel QSV) не найден — используется CPU x265/x264.';
    setSw('setOverlap', 'setOverlapTxt', !!S.accel.overlap_encode, S.accel.overlap_encode ? 'Совмещение: вкл' : 'Совмещение: выкл');
    setSw('setParallel', 'setParallelTxt', !!S.accel.parallel_pov, S.accel.parallel_pov ? '2 CS2: вкл' : '2 CS2: выкл');
    setSw('setGentle', 'setGentleTxt', !!S.accel.low_impact, S.accel.low_impact ? 'Щадящий: вкл' : 'Щадящий: выкл');
    $('setOutDir').textContent = (S.status && S.status.out_dir) || '—';
    const g = S.gpu || {};
    $('setHw').textContent = `GPU-кодек: ${g.label || 'не найден'}` + (gpuOk ? ` · HEVC: ${g.hevc || '—'} · H.264: ${g.h264 || '—'}` : '') + ' · лимит временных файлов: 5 ГБ';
  }
  function openSettingsModal() {
    renderSettings();
    $('settingsModal').hidden = false;
    syncBodyModal();
    setTimeout(() => { try { $('setClose').focus(); } catch (e) { /* ignore */ } }, 40);
  }
  function closeSettingsModal() {
    $('settingsModal').hidden = true;
    syncBodyModal();
  }
  async function saveAccel() {
    try {
      const r = await invoke('set_accel_settings', {
        gpuEncode: !!S.accel.gpu_encode,
        overlapEncode: !!S.accel.overlap_encode,
        parallelPov: !!S.accel.parallel_pov,
        lowImpact: !!S.accel.low_impact
      });
      if (r && r.accel) S.accel = Object.assign({}, S.accel, r.accel);
      if (r && r.gpu) S.gpu = Object.assign({}, S.gpu, r.gpu);
      renderSettings();
    } catch (e) { toast(String(e), true); }
  }
  async function toggleAccel(key) {
    if (key === 'gpu_encode' && !(S.gpu && S.gpu.available)) return;
    S.accel[key] = !S.accel[key];
    renderSettings();
    await saveAccel();
    const msgs = {
      gpu_encode: S.accel.gpu_encode ? 'GPU-кодирование включено' : 'GPU-кодирование выключено',
      overlap_encode: S.accel.overlap_encode ? 'Совмещение кодирования с записью включено' : 'Совмещение выключено',
      parallel_pov: S.accel.parallel_pov ? 'Параллельные проходы CS2 включены (экспериментально)' : 'Параллельные проходы CS2 выключены',
      low_impact: S.accel.low_impact ? 'Щадящий режим включён' : 'Щадящий режим выключен'
    };
    toast(msgs[key] || 'Сохранено');
  }
  async function toggleKillfeed() {
    const next = !(S.killfeed !== false);
    try {
      const r = await invoke('set_killfeed', { enabled: next });
      S.killfeed = r && typeof r.killfeed === 'boolean' ? r.killfeed : next;
      renderSettings();
      applyKillfeedSwitch();
      if (S.info && S.step === 'setup') refreshSelection();
      toast(S.killfeed ? 'Кастомный киллфид включён' : 'Кастомный киллфид выключен — в клипах останется стандартный киллфид CS2');
    } catch (e) { toast(String(e), true); }
  }
  function setupSettings() {
    $('btnSettings').addEventListener('click', openSettingsModal);
    $('setClose').addEventListener('click', closeSettingsModal);
    $('setGpu').addEventListener('click', () => toggleAccel('gpu_encode'));
    $('setOverlap').addEventListener('click', () => toggleAccel('overlap_encode'));
    $('setParallel').addEventListener('click', () => toggleAccel('parallel_pov'));
    $('setGentle').addEventListener('click', () => toggleAccel('low_impact'));
    $('setChangeOut').addEventListener('click', () => openOutDirModal('change'));
    renderSettings();
  }

  function openOutDirModal(mode) {
    if (S.job && S.job.state === 'running') { toast('Идёт нарезка — папку пока менять нельзя', true); return; }
    const m = mode === 'change' ? 'change' : 'first';
    S.outDirMode = m;
    const cur = (S.status && S.status.out_dir) || 'E:\\Highlights';
    S.outDirDraft = cur;
    $('odPath').textContent = cur;
    const first = m === 'first';
    $('odTitle').textContent = first ? 'Куда сохранять хайлайты?' : 'Папка сохранения';
    $('odMeta').textContent = first ? 'Первый запуск · HAYLAYTCS' : 'Настройки · HAYLAYTCS';
    $('odText').textContent = first
      ? 'В этой папке будут лежать клипы, библиотека и база моментов. Можно оставить путь по умолчанию или выбрать другую папку — приложение запомнит выбор и больше не спросит.'
      : 'Выбери папку для новых клипов, библиотеки и базы моментов. Уже сохранённые файлы останутся на старых местах, а приложение запомнит новый путь.';
    $('odSaveTxt').textContent = first ? 'Сохранять сюда' : 'Сохранить папку';
    $('odCancel').hidden = first;
    $('odClose').hidden = first;
    $('odSave').disabled = false;
    $('outDirModal').hidden = false;
    syncBodyModal();
    setTimeout(() => { try { $('odSave').focus(); } catch (e) { /* ignore */ } }, 40);
  }

  function closeOutDirModal() {
    if (S.outDirMode === 'first') return; // первый запуск: пока не выберем папку, не закрываем
    S.outDirMode = null;
    $('outDirModal').hidden = true;
    syncBodyModal();
  }

  function setOutDirUi(dir) {
    if (S.status) {
      S.status.out_dir = dir;
      S.status.out_exists = true;
      S.status.needs_out_dir = false;
    }
    $('outDir').textContent = dir;
    $('btnOpenOut').title = 'Открыть папку ' + dir;
    if ($('setOutDir')) $('setOutDir').textContent = dir;
    if (S.status) renderTicker(S.status);
  }

  function setupOutDirModal() {
    $('odPick').addEventListener('click', async () => {
      try {
        const sel = await TAURI.dialog.open({ directory: true, multiple: false, title: 'Куда сохранять хайлайты' });
        if (sel) {
          const p = Array.isArray(sel) ? sel[0] : sel;
          if (p) { S.outDirDraft = String(p); $('odPath').textContent = S.outDirDraft; }
        }
      } catch (e) { toast('Не получилось выбрать папку: ' + e, true); }
    });
    $('odSave').addEventListener('click', async () => {
      const btn = $('odSave');
      if (btn.disabled) return;
      const path = String(S.outDirDraft || '').trim();
      if (!path) { toast('Выбери папку для сохранения', true); return; }
      btn.disabled = true;
      try {
        const r = await invoke('set_out_dir', { path });
        const dir = r && r.out_dir ? r.out_dir : path;
        setOutDirUi(dir);
        S.outDirMode = null;
        $('outDirModal').hidden = true;
        syncBodyModal();
        await Promise.all([loadLibrary(), loadMoments()]);
        toast('Хайлайты сохраняются в ' + dir);
      } catch (e) {
        btn.disabled = false;
        toast(String(e), true);
      }
    });
    $('odCancel').addEventListener('click', closeOutDirModal);
    $('odClose').addEventListener('click', closeOutDirModal);
    $('libChangeOut').addEventListener('click', () => openOutDirModal('change'));
    $('momChangeOut').addEventListener('click', () => openOutDirModal('change'));
  }

  /* ---------------- all moments (base) ---------------- */
  function fmtDate(iso) {
    const m = String(iso || '').match(/^(\d{4})-(\d{2})-(\d{2})/);
    return m ? `${m[3]}.${m[2]}.${m[1]}` : (iso || '');
  }
  const momentFavKey = (slug, id) => slug + '|' + id;

  async function loadMoments() {
    try {
      const r = await invoke('get_moments');
      if (!r || !r.ok) return;
      S.moments = r;
      const cnt = (r.totals && r.totals.moments) || 0;
      const badge = $('momCount');
      badge.hidden = cnt === 0;
      badge.textContent = cnt > 999 ? '999+' : cnt;
      updateLibBadge();
      if (S.view === 'moments') renderMoments();
      else if (S.view === 'library') renderLibrary();
    } catch (e) { /* ignore */ }
  }

  function momentsCounts() {
    const M = S.moments || { demos: [], favorites: [] };
    const favs = new Set(M.favorites || []);
    let all = 0, fav = 0, cut = 0;
    (M.demos || []).forEach(d => (d.highlights || []).forEach(h => {
      all++;
      if (favs.has(momentFavKey(d.slug, h.id))) fav++;
      if (h.cut) cut++;
    }));
    return { all, fav, cut, uncut: all - cut };
  }

  function momentMatchesQuery(d, h, tokens) {
    if (!tokens.length) return true;
    const tags = (h.tags || []).map(t => t + ' ' + tagRu(t)).join(' ');
    const hay = [h.player, d.map, d.demo_name, KIND_RU[h.kind] || '', h.kind, tagRu(h.category), h.category,
      'r' + h.round, 'раунд ' + h.round, tags, h.cut ? h.cut.file : '', d.date].join(' ').toLowerCase();
    return tokens.every(t => hay.includes(t));
  }

  function momentRowHtml(d, h, favs) {
    const fav = favs.has(momentFavKey(d.slug, h.id));
    const tags = (h.tags || []).filter(t => t !== 'FUNNY DEATH').map(tagRu).join(' · ');
    const cut = h.cut;
    const cutDelta = h.cut_seconds > 0.05 ? `<span class="cut">−${Number(h.cut_seconds).toFixed(1)} с</span>` : '';
    const top = `<div class="mtop"><span class="k${kindCls(h.kind)}">${esc(KIND_RU[h.kind] || h.kind)}</span>` +
      `<span class="who">${esc(h.player)}</span><span class="rnd">R${h.round}</span>` +
      `<span class="meta">${tags ? esc(tags) : '—'}</span>${cutDelta}<span class="d">${Number(h.duration || 0).toFixed(1)} с</span></div>`;
    const star = `<button class="mstar${fav ? ' on' : ''}" type="button" data-fav="1" data-id="${esc(h.id)}" aria-pressed="${fav ? 'true' : 'false'}" aria-label="${fav ? 'Убрать из избранного' : 'В избранное'}" title="${fav ? 'Убрать из избранного' : 'В избранное'}">${ICON_STAR}</button>`;
    let store, actions;
    if (cut) {
      const outDir = S.status ? S.status.out_dir : '';
      const full = cut.path || (outDir + '\\' + cut.slug + '\\' + String(cut.file).replace(/\//g, '\\'));
      store = `<div class="mstore">` + (cut.is_2pov ? '<span class="pov">2 POV</span>' : '') +
        `<span class="sz">${esc(fmtMB(Number(cut.size_mb) || 0))}</span>` +
        `<span class="fp" title="${esc(full)}">${esc(full)}</span></div>`;
      actions = `<div class="macts">${star}` +
        `<button class="act watch" type="button" data-view="1" data-id="${esc(h.id)}">Смотреть</button>` +
        `<button class="act" type="button" data-recut="1" data-id="${esc(h.id)}" title="Записать клип заново с другими настройками">Перерезать</button>` +
        `<button class="mwhere" type="button" data-reveal="1" data-id="${esc(h.id)}" title="Показать файл в проводнике">${ICON_FOLDER}Где</button>` +
        `<button class="micon danger" type="button" data-del="1" data-id="${esc(h.id)}" title="Удалить момент и клип" aria-label="Удалить момент">${ICON_TRASH}</button></div>`;
    } else {
      store = '<div class="mstore none">клипа ещё нет — момент хранится только в базе</div>';
      actions = `<div class="macts">${star}` +
        `<button class="act" type="button" data-cut="1" data-id="${esc(h.id)}">Нарезать</button>` +
        `<button class="micon danger" type="button" data-del="1" data-id="${esc(h.id)}" title="Удалить момент из базы" aria-label="Удалить момент">${ICON_TRASH}</button></div>`;
    }
    return `<div class="mmrow${cut ? ' iscut' : ''}" data-id="${esc(h.id)}"><div class="mmain">${top}${store}</div>${actions}</div>`;
  }

  function renderMoments() {
    const M = S.moments;
    const outDir = (S.status && S.status.out_dir) || (M && M.out_dir) || '';
    const demos = (M && M.demos) || [];
    const counts = momentsCounts();
    $('momFilters').querySelectorAll('.chipbtn').forEach(b => {
      b.classList.toggle('on', b.dataset.mf === S.momFilter);
      const el = b.querySelector('b');
      const n = counts[b.dataset.mf] || 0;
      if (el) el.textContent = n;
    });
    if ($('momSort')) $('momSort').value = S.momSort;
    const emptyBox = $('momEmpty');
    if (!M) {
      $('momSub').textContent = (outDir ? outDir + ' · ' : '') + 'загружаю базу моментов…';
      $('momStats').innerHTML = '';
      $('momList').innerHTML = '';
      emptyBox.hidden = true;
      return;
    }
    const favs = new Set(M.favorites || []);
    const t = M.totals || { moments: 0, demos: 0, clips: 0, mb: 0, folder_mb: 0, archive_mb: 0 };
    const archiveNote = t.archive_mb ? ` · демки в архиве ${fmtMB(t.archive_mb)}` : '';
    $('momSub').textContent = outDir + ' · ' + plural(demos.length, 'демка', 'демки', 'демок') + ' в базе · ' + plural(t.moments || 0, 'момент', 'момента', 'моментов');
    $('momStats').innerHTML =
      `<div class="mstat" style="--i:0"><span class="msl">Моментов в базе</span><b>${t.moments || 0}</b><small>${plural(demos.length, 'демка', 'демки', 'демок')} · ★ ${counts.fav} в избранном</small></div>` +
      `<div class="mstat c2" style="--i:1"><span class="msl">Нарезано клипов</span><b>${t.clips || 0}</b><small>${t.clips ? fmtMB(t.mb || 0) + ' клипами' : 'пока ничего не нарезано'}</small></div>` +
      `<div class="mstat c3" style="--i:2"><span class="msl">Занято хайлайтами</span><b>${fmtMB(t.mb || 0)}</b><small>папки матчей ${fmtMB(t.folder_mb || 0)}${esc(archiveNote)}</small></div>` +
      `<div class="mstat c4" style="--i:3"><span class="msl">Где лежат</span><b class="path" title="${esc(outDir)}">${esc(outDir)}</b><small>папка сохранения</small></div>`;
    const tokens = String(S.momQuery || '').toLowerCase().trim().split(/\s+/).filter(Boolean).map(x => x.replace(/^#/, ''));
    const filterActive = S.momFilter !== 'all' || tokens.length > 0;
    const byName = (a, b) => String(a.player || '').localeCompare(String(b.player || ''), 'ru', { sensitivity: 'base' });
    const sortList = arr => {
      const out = arr.slice();
      if (S.momSort === 'score') {
        out.sort((a, b) => (b.score || 0) - (a.score || 0) || (a.start_tick || 0) - (b.start_tick || 0));
      } else if (S.momSort === 'round') {
        out.sort((a, b) => (a.round || 0) - (b.round || 0) || (b.score || 0) - (a.score || 0) || byName(a, b));
      } else {
        // по имени игрока (А→Я), затем по счёту
        out.sort((a, b) => byName(a, b) || (b.score || 0) - (a.score || 0) || (a.start_tick || 0) - (b.start_tick || 0));
      }
      return out;
    };
    let html = '';
    demos.forEach((d, di) => {
      const all = d.highlights || [];
      const filtered = all.filter(h => {
        if (S.momFilter === 'fav' && !favs.has(momentFavKey(d.slug, h.id))) return false;
        if (S.momFilter === 'cut' && !h.cut) return false;
        if (S.momFilter === 'uncut' && h.cut) return false;
        return momentMatchesQuery(d, h, tokens);
      });
      if (!filtered.length) return;
      const list = sortList(filtered);
      const expanded = S.momExpanded.has(d.slug);
      const allFav = all.filter(h => favs.has(momentFavKey(d.slug, h.id))).length;
      const allCut = all.filter(h => h.cut).length;
      const score = d.score || {};
      const folder = d.folder || d.slug;
      const folderPath = d.folder_path || (outDir + '\\' + folder);
      const folderExists = !!d.folder_exists;
      const archiveExists = !!d.archive_exists;
      const archiveMb = Number(d.archive_mb || 0);
      const arch = archiveExists
        ? `<span class="arch ok" title="Копия демки: ${esc(d.archive_path || '')}">демка в архиве · ${esc(fmtMB(archiveMb))}</span>`
        : `<span class="arch miss" title="Закинь демку ещё раз — приложение сохранит копию в архив">демка не в архиве — закинь ещё раз</span>`;
      const statsHtml = `<span><b>${list.length}</b>${filterActive ? ' из ' + all.length : ''} ${pluralWord(list.length, 'момент', 'момента', 'моментов')}</span>` +
        `<span>★ <b>${allFav}</b></span>` +
        `<span>нарезано <b>${allCut}</b></span>` +
        `<span>клипы <b>${esc(fmtMB(d.clips_mb || 0))}</b></span>` +
        `<span>папка <b>${esc(fmtMB(d.folder_mb || 0))}</b></span>`;
      html += `<section class="mgroup${expanded ? ' open' : ''}" data-slug="${esc(d.slug)}" style="--i:${Math.min(di, 8)}">` +
        `<div class="mghead" role="button" tabindex="0" aria-expanded="${expanded ? 'true' : 'false'}" data-mg-toggle="${esc(d.slug)}" title="${expanded ? 'Свернуть список моментов' : 'Показать все моменты этого матча'}"><div class="mginfo">` +
        `<div class="mgtitle"><span class="mgmap">${esc(String(d.map || 'CS2').toUpperCase())}</span>` +
        `<span class="mgscore"><span class="ct">CT</span> <b class="ct">${score.CT || 0}</b> : <b class="t">${score.T || 0}</b> <span class="t">T</span></span>` +
        `<span class="mgdate">${esc(fmtDate(d.date || d.added_at))}</span>` +
        `<span class="mgdemo" title="${esc(d.demo_name)}">${esc(d.demo_name || '')}</span></div>` +
        `<div class="mgstats">${statsHtml}</div>` +
        `<div class="mgpath"><b>папка:</b> <span class="p">${esc(folderPath)}</span>${folderExists ? '' : ' <span>· появится после первой нарезки</span>'} ${arch}</div>` +
        `</div><div class="mgright"><div class="mgacts">` +
        `<button class="btn ghost" type="button" data-mg-act="folder" data-slug="${esc(d.slug)}" title="Открыть ${esc(folderPath)}">Открыть папку</button>` +
        `<button class="btn ghost danger" type="button" data-mg-act="forget" data-slug="${esc(d.slug)}" title="Удалить матч полностью: клипы, папка, моменты, архив и библиотека">Удалить матч</button>` +
        `</div><span class="mgtoggle">${expanded ? 'Свернуть' : 'Моменты'} <span class="mgchev">▾</span></span></div></div>` +
        `<div class="mrows"${expanded ? '' : ' hidden'}>` + list.map(h => momentRowHtml(d, h, favs)).join('') + '</div></section>';
    });
    $('momList').innerHTML = html;
    if (!html) {
      emptyBox.hidden = false;
      const tb = emptyBox.querySelector('b'), sp = emptyBox.querySelector('span');
      if (!demos.length) {
        tb.textContent = 'Пока пусто';
        sp.textContent = 'Закинь демку на вкладке «Демка» — все найденные моменты появятся здесь и останутся в базе.';
      } else if (S.momFilter === 'fav' && !counts.fav) {
        tb.textContent = 'В избранном пока пусто';
        sp.textContent = 'Нажми ★ на любом моменте — он появится здесь и останется в избранном.';
      } else if (S.momFilter === 'cut' && !counts.cut) {
        tb.textContent = 'Нарезанных моментов нет';
        sp.textContent = 'Нажми «Нарезать» у момента или нарежь клипы на вкладке «Игроки».';
      } else if (S.momFilter === 'uncut' && !counts.uncut) {
        tb.textContent = 'Все моменты уже нарезаны';
        sp.textContent = 'Или клипов с такими условиями нет — попробуй другой фильтр.';
      } else {
        tb.textContent = 'Ничего не найдено';
        sp.textContent = 'Попробуй другой запрос или сбрось фильтр.';
      }
    } else {
      emptyBox.hidden = true;
    }
  }

  function expandAllMomentGroups() {
    if (!S.moments) return;
    (S.moments.demos || []).forEach(d => S.momExpanded.add(d.slug));
  }
  function momentsFilterActive(filter, query) {
    return filter !== 'all' || !!String(query || '').trim();
  }
  function applyMomentsFilterChange(newFilter, newQuery) {
    const wasActive = momentsFilterActive(S.momFilter, S.momQuery);
    S.momFilter = newFilter;
    S.momQuery = newQuery;
    const nowActive = momentsFilterActive(S.momFilter, S.momQuery);
    if (!wasActive && nowActive) {
      S.momSavedExpanded = new Set(S.momExpanded);
      expandAllMomentGroups();
    } else if (wasActive && !nowActive) {
      S.momExpanded = S.momSavedExpanded ? new Set(S.momSavedExpanded) : new Set();
      S.momSavedExpanded = null;
    } else if (nowActive) {
      expandAllMomentGroups();
    }
    renderMoments();
  }

  function setupMoments() {
    try {
      const savedSort = localStorage.getItem('hltc.momSort.v1');
      if (savedSort === 'name' || savedSort === 'score' || savedSort === 'round') S.momSort = savedSort;
    } catch (e) { /* ignore */ }
    if ($('momSort')) $('momSort').value = S.momSort;
    $('momFilters').addEventListener('click', e => {
      const b = e.target.closest('[data-mf]');
      if (!b) return;
      applyMomentsFilterChange(b.dataset.mf, S.momQuery);
    });
    $('momSearch').addEventListener('input', e => { applyMomentsFilterChange(S.momFilter, e.target.value || ''); });
    $('momSort').addEventListener('change', e => {
      const v = e.target.value;
      S.momSort = (v === 'score' || v === 'round') ? v : 'name';
      try { localStorage.setItem('hltc.momSort.v1', S.momSort); } catch (err) { /* ignore */ }
      renderMoments();
    });
    $('momFolder').addEventListener('click', () => invoke('open_folder', { slug: null }).catch(e => toast(String(e), true)));
    $('momList').addEventListener('click', onMomentsClick);
    $('momList').addEventListener('keydown', e => {
      if (e.key !== 'Enter' && e.key !== ' ') return;
      const t = e.target.closest('[data-mg-toggle]');
      if (!t || e.target.closest('button')) return;
      e.preventDefault();
      t.click();
    });
  }

  async function onMomentsClick(e) {
    const M = S.moments;
    if (!M) return;
    const mg = e.target.closest('[data-mg-act]');
    if (mg) {
      const d = (M.demos || []).find(x => x.slug === mg.dataset.slug);
      if (!d) return;
      const act = mg.dataset.mgAct;
      const folder = d.folder || d.slug;
      if (act === 'folder') {
        if (!d.folder_exists) { toast('Папка матча ещё не создана — появится после первой нарезки'); return; }
        invoke('open_folder', { slug: folder }).catch(err => toast(String(err), true));
      } else if (act === 'forget') {
        if (!confirm(`Удалить матч ${String(d.map || '').toUpperCase()} (${d.demo_name || d.slug}) полностью?\n\nБудут удалены: моменты из базы, папка матча с клипами, архивная копия демки и запись в библиотеке. Дубли этой же демки тоже удалятся. Это действие нельзя отменить.`)) return;
        try {
          const r = await invoke('delete_demo_moments', { slug: d.slug });
          toast('Матч удалён полностью');
          await Promise.all([loadMoments(), loadLibrary()]);
          forgetDeletedMatchUi((r && r.deleted_slugs) || [d.slug], d.demo_name);
        } catch (err) { toast(String(err), true); }
      }
      return;
    }
    const toggle = e.target.closest('[data-mg-toggle]');
    if (toggle) {
      const slug = toggle.dataset.mgToggle;
      if (S.momExpanded.has(slug)) S.momExpanded.delete(slug); else S.momExpanded.add(slug);
      renderMoments();
      return;
    }
    const row = e.target.closest('.mmrow');
    const grp = e.target.closest('.mgroup');
    if (!row || !grp) return;
    const d = (M.demos || []).find(x => x.slug === grp.dataset.slug);
    if (!d) return;
    const h = (d.highlights || []).find(x => x.id === row.dataset.id);
    if (!h) return;
    const favBtn = e.target.closest('[data-fav]');
    if (favBtn) {
      favBtn.disabled = true;
      try {
        const r = await invoke('toggle_favorite', { key: momentFavKey(d.slug, h.id) });
        M.favorites = r.favorites || [];
        toast(r.favorite ? '★ Добавлено в избранное' : 'Убрано из избранного');
        renderMoments();
      } catch (err) { favBtn.disabled = false; toast(String(err), true); }
      return;
    }
    if (e.target.closest('[data-view]')) {
      if (h.cut) openClip(h, h.cut); else toast('Клип не найден', true);
      return;
    }
    if (e.target.closest('[data-reveal]')) {
      if (h.cut) invoke('reveal_clip', { slug: h.cut.slug, file: h.cut.file }).catch(err => toast(String(err), true));
      return;
    }
    const recutBtn = e.target.closest('[data-recut]');
    if (recutBtn) { openSingleCutModal({ mode: 'base', demo: d, h, btn: recutBtn, recut: true, cut: h.cut }); return; }
    const cutBtn = e.target.closest('[data-cut]');
    if (cutBtn) { openSingleCutModal({ mode: 'base', demo: d, h, btn: cutBtn }); return; }
    if (e.target.closest('[data-del]')) { deleteMomentUi(d, h); }
  }

  async function startBaseCut(demo, h, btn, opts) {
    if (S.job && S.job.state === 'running') { toast('Идёт нарезка — дождись окончания', true); return; }
    if (S.step === 'busy') { toast('Анализирую демку — секунду…'); return; }
    const old = btn ? btn.textContent : '';
    if (btn) { btn.disabled = true; btn.textContent = 'Готовлю…'; }
    try {
      const prep = await invoke('prepare_from_base', { slug: demo.slug });
      closeClip(); closeMoments();
      S.info = {
        upload_id: prep.upload_id, name: prep.name, meta: prep.meta,
        highlights: prep.highlights, slug: prep.slug, me: prep.me || (S.status && S.status.me)
      };
      S.upload = { id: prep.upload_id, name: prep.name };
      S.selectedPlayers = new Set();
      S.selectedCats = new Set((S.status && S.status.default_categories) || []);
      S.faceit = {}; S.faceitFor = null; S.faceitState = 'idle'; S.faceitReq++;
      S.cutIndex = {};
      S.job = null;
      const hh = (prep.highlights || []).find(x => x.id === h.id);
      if (!hh) throw new Error('Момент не найден в демке');
      if (btn) { btn.disabled = false; btn.textContent = old || 'Нарезать'; }
      await startSingleCut(hh, btn, true, opts);
    } catch (err) {
      if (btn) { btn.disabled = false; btn.textContent = old || 'Нарезать'; }
      toast(String(err), true);
    }
  }

  // после полного удаления матча убираем ссылки на него из текущего состояния приложения
  function forgetDeletedMatchUi(slugs, demoName) {
    const names = new Set((slugs || []).map(String));
    if (demoName) names.add(String(demoName));
    const clipSlug = S.clipInfo && S.clipInfo.slug;
    if (clipSlug && (names.has(clipSlug) || (S.job && names.has(S.job.slug)))) {
      try { closeClip(); } catch (e) { /* ignore */ }
    }
    if (S.info && (names.has(S.info.slug) || names.has(S.info.name) || names.has(S.upload && S.upload.name))) {
      S.info = null; S.upload = null;
    }
    if (S.job && names.has(S.job.slug)) {
      S.job = null; S.singleMode = false;
      try { stopPolling(); } catch (e) { /* ignore */ }
    }
    if (!S.info && (S.step === 'setup' || S.step === 'busy' || S.step === 'progress' || S.step === 'done')) {
      S.step = 'drop';
      if (S.view === 'cut') showStep('drop');
    }
    updateRail();
  }

  async function deleteMomentUi(demo, h) {
    const name = `${h.player} · R${h.round} · ${KIND_RU[h.kind] || h.kind}`;
    const cut = h.cut;
    const msg = cut
      ? `Удалить момент «${name}»?\n\nКлип ${cut.file} (${fmtMB(Number(cut.size_mb) || 0)}) будет удалён с диска, библиотека обновится.`
      : `Удалить момент «${name}» из базы?\n\nКлипа ещё нет — файлы на диске не тронем.`;
    if (!confirm(msg)) return;
    try {
      const r = await invoke('delete_moment', { slug: demo.slug, id: h.id });
      delete S.cutIndex[h.id];
      if (cut && S.clipInfo && S.clipInfo.slug === cut.slug && S.clipInfo.file === cut.file) closeClip();
      if (S.job && Array.isArray(S.job.results) && S.job.slug === demo.slug) {
        S.job.results = S.job.results.filter(x => x.id !== h.id && !(cut && x.file && cut.file && String(x.file) === String(cut.file)));
        if (!S.job.results.length) { S.job = null; S.singleMode = false; if (S.step === 'done') S.step = 'drop'; }
        updateRail();
      }
      await Promise.all([loadLibrary(), loadMoments()]);
      toast(r && r.deleted_clip ? 'Момент удалён · клип ' + fmtMB(Number(cut.size_mb) || 0) + ' удалён с диска' : 'Момент удалён из базы');
    } catch (err) {
      toast(String(err), true);
      await Promise.all([loadLibrary(), loadMoments()]);
    }
  }

  /* ---------------- library + match modal ---------------- */
  async function loadLibrary() {
    try {
      const r = await invoke('get_library');
      S.library = r.matches || [];
      updateLibBadge();
      renderLibrary();
    } catch (e) { /* ignore */ }
  }
  function teamOf(p) {
    const s = String((p && p.team) || '').toUpperCase();
    if (s === 'CT' || s === '3') return 'CT';
    if (s === 'T' || s === '2') return 'T';
    return '';
  }
  function demoCounts(d) {
    const hs = (d && d.highlights) || [];
    let cut = 0;
    hs.forEach(h => { if (h.cut) cut++; });
    return { all: hs.length, cut, uncut: hs.length - cut };
  }
  function libraryItems() {
    const lib = Array.isArray(S.library) ? S.library : [];
    const demos = (S.moments && Array.isArray(S.moments.demos)) ? S.moments.demos : [];
    const used = new Set();
    const items = [];
    const pick = m => {
      let d = demos.find(x => x.slug === m.slug);
      if (!d) d = demos.find(x => x.folder === m.slug && x.demo_name === m.demo_name && !used.has(x.slug));
      if (!d) d = demos.find(x => x.demo_name && m.demo_name && x.demo_name === m.demo_name && !used.has(x.slug));
      if (!d) d = demos.find(x => x.folder === m.slug && !used.has(x.slug));
      return d || null;
    };
    for (const m of lib) {
      const d = pick(m);
      if (d) used.add(d.slug);
      items.push({
        key: m.slug, libSlug: m.slug, demoSlug: d ? d.slug : null, lib: m, demo: d,
        map: m.map || (d && d.map) || 'CS2',
        score: m.score || (d && d.score) || {},
        demo_name: m.demo_name || (d && d.demo_name) || m.slug,
        date: m.added_at || (d && (d.added_at || d.date)) || '',
        clips_count: Number(m.clips_count || 0), total_mb: Number(m.total_mb || 0)
      });
    }
    const usedDemoNames = new Set(items.map(x => x.demo_name).filter(Boolean));
    for (const d of demos) {
      if (used.has(d.slug)) continue;
      if (d.demo_name && usedDemoNames.has(d.demo_name)) continue;
      usedDemoNames.add(d.demo_name || '');
      items.push({
        key: d.slug, libSlug: null, demoSlug: d.slug, lib: null, demo: d,
        map: d.map || 'CS2', score: d.score || {}, demo_name: d.demo_name || d.slug,
        date: d.added_at || d.date || '', clips_count: 0, total_mb: 0
      });
    }
    items.sort((a, b) => String(b.date || '').localeCompare(String(a.date || '')) || String(a.map || '').localeCompare(String(b.map || '')));
    return items;
  }
  function updateLibBadge() {
    const badge = $('libCount');
    if (!badge) return;
    const cnt = libraryItems().length;
    badge.hidden = cnt === 0;
    badge.textContent = cnt > 99 ? '99+' : cnt;
  }
  function renderLibrary() {
    const outDir = S.status ? S.status.out_dir : 'E:\\Highlights';
    const items = libraryItems();
    updateLibBadge();
    $('libSub').textContent = outDir + ' · локально' + (items.length ? ' · матчей: ' + items.length : '');
    $('libEmpty').hidden = items.length > 0;
    $('libGrid').innerHTML = items.map((it, i) => {
      const m = it.lib, d = it.demo;
      const date = String(it.date || '').replace('T', ' ').slice(0, 16);
      const playersArr = (d && d.players && d.players.length ? d.players : (m && m.players) || []);
      const players = playersArr.map(p => `<span>${esc(p.name)}</span>`).join('');
      const c = demoCounts(d);
      const sc = it.score || {};
      const momentsLine = d
        ? `<div class="lmom"><span>моментов <b>${c.all}</b></span><span>нарезано <b>${c.cut}</b></span><span>не нарезано <b>${c.uncut}</b></span></div>`
        : '';
      const acts = `<button class="btn" data-act="open" type="button">Открыть матч</button>` +
        (it.libSlug ? `<button class="btn ghost" data-act="folder" type="button">Папка</button>` : '') +
        `<button class="btn ghost danger" data-act="delete" type="button">Удалить матч</button>`;
      return `<article class="lcard" data-key="${esc(it.key)}" style="--i:${i}">` +
        `<div style="display:flex;justify-content:space-between;gap:8px;align-items:flex-start"><div style="min-width:0"><div class="lmap">${esc(it.map)}</div><div class="lslug">${esc(it.demo_name || '')}</div></div><div class="ldate">${esc(date)}</div></div>` +
        `<div class="lpl">${players}</div>` +
        `<div class="lstats"><span><b>${it.clips_count}</b> ${pluralWord(it.clips_count, 'клип', 'клипа', 'клипов')}</span><span><b>${esc(fmtMB(it.total_mb || 0))}</b></span><span>CT <b>${sc.CT || 0}</b> : <b>${sc.T || 0}</b> T</span></div>` +
        momentsLine +
        `<div class="lacts">${acts}</div></article>`;
    }).join('');
  }
  $('libGrid').addEventListener('click', async e => {
    const btn = e.target.closest('[data-act]');
    if (!btn) return;
    const key = btn.closest('.lcard').dataset.key;
    const it = libraryItems().find(x => x.key === key);
    const act = btn.dataset.act;
    if (act === 'open') {
      openMatchInSetup(key);
    } else if (act === 'folder') {
      invoke('open_folder', { slug: it && it.libSlug ? it.libSlug : key }).catch(err => toast(String(err), true));
    } else if (act === 'delete') {
      if (!it) return;
      const delSlug = it.demoSlug || it.libSlug || it.key || key;
      const what = it.demo_name || delSlug;
      if (!confirm(`Удалить матч ${String(it.map || '').toUpperCase()} (${what}) полностью?\n\nБудут удалены: клипы и папка матча, моменты из базы, архивная копия демки и запись в библиотеке. Дубли этой же демки тоже удалятся. Это действие нельзя отменить.`)) return;
      try {
        const r = await invoke('delete_match', { slug: delSlug });
        toast('Матч удалён полностью');
        await Promise.all([loadLibrary(), loadMoments()]);
        forgetDeletedMatchUi((r && r.deleted_slugs) || [delSlug], it.demo_name);
      } catch (err) { toast(String(err), true); }
    }
  });

  async function openMatchInSetup(key) {
    if (S.job && S.job.state === 'running') { toast('Идёт нарезка — дождись окончания', true); return; }
    if (S.step === 'busy') { toast('Уже загружаю матч — секунду…'); return; }
    const items = libraryItems();
    const it = items.find(x => x.key === key) || items.find(x => x.libSlug === key) || items.find(x => x.demoSlug === key);
    if (!it) { toast('Матч не найден', true); return; }
    if (!it.demo) { toast('База моментов по этому матчу не найдена — закинь демку ещё раз', true); return; }
    const demo = it.demo;
    $('busyFile').textContent = it.demo_name || demo.demo_name || '';
    let bi = 0;
    $('busyStage').textContent = BUSY_STAGES[0];
    clearInterval(S.busyTimer);
    S.busyTimer = setInterval(() => { bi = Math.min(bi + 1, BUSY_STAGES.length - 1); $('busyStage').textContent = BUSY_STAGES[bi]; }, 650);
    showStep('busy');
    try {
      const prep = await invoke('prepare_from_base', { slug: demo.slug });
      clearInterval(S.busyTimer); S.busyTimer = null;
      S.info = {
        upload_id: prep.upload_id, name: prep.name, meta: prep.meta,
        highlights: prep.highlights, slug: prep.slug, me: prep.me || (S.status && S.status.me)
      };
      S.upload = { id: prep.upload_id, name: prep.name };
      S.selectedPlayers = new Set();
      S.selectedCats = new Set((S.status && S.status.default_categories) || []);
      S.quality = (S.status && S.status.default_quality) || 'hevc26';
      if ($('qualitySel')) $('qualitySel').value = S.quality;
      S.faceit = {}; S.faceitFor = null; S.faceitState = 'idle'; S.faceitReq++;
      S.cutIndex = {};
      S.job = null; S.singleMode = false; S.cameFromBase = false;
      await loadLibrary();
      showStep('setup');
      renderSetup();
      window.scrollTo({ top: 0 });
    } catch (err) {
      clearInterval(S.busyTimer); S.busyTimer = null;
      toast(String(err), true);
      showView('library');
    }
  }

  $('libFolder').addEventListener('click', () => invoke('open_folder', { slug: null }).catch(e => toast(String(e), true)));

  /* ---------------- обновления (GitHub Releases) ---------------- */
  function cleanErr(e) {
    let s = e && e.message ? e.message : String(e ?? '');
    s = s.replace(/^Error:\s*/i, '').trim();
    return s || 'неизвестная ошибка';
  }
  function fmtBytes(bytes) {
    if (!bytes || bytes <= 0) return '';
    return (bytes / (1024 * 1024)).toFixed(1).replace('.', ',') + ' МБ';
  }
  function inlineMd(s) {
    const parts = esc(s).split(/(`[^`]+`)/g);
    return parts.map(p => {
      if (p.length > 1 && p.startsWith('`') && p.endsWith('`')) return '<code>' + p.slice(1, -1) + '</code>';
      return p.replace(/\*\*([^*]+)\*\*/g, '<strong>$1</strong>').replace(/(^|[^*])\*([^*\n]+)\*/g, '$1<em>$2</em>');
    }).join('');
  }
  function renderReleaseNotes(md) {
    const lines = String(md || '').replace(/\r\n?/g, '\n').split('\n');
    let html = '', list = '', para = [], code = null;
    const flushPara = () => { if (para.length) { html += '<p>' + para.map(inlineMd).join('<br>') + '</p>'; para = []; } };
    const closeList = () => { if (list) { html += '</' + list + '>'; list = ''; } };
    for (const raw of lines) {
      const line = raw.replace(/\t/g, '  ');
      const trim = line.trim();
      if (/^```/.test(trim)) {
        flushPara(); closeList();
        if (code === null) code = [];
        else { html += '<pre><code>' + esc(code.join('\n')) + '</code></pre>'; code = null; }
        continue;
      }
      if (code !== null) { code.push(raw); continue; }
      if (!trim) { flushPara(); closeList(); continue; }
      if (/^(-{3,}|\*{3,}|_{3,})$/.test(trim)) { flushPara(); closeList(); html += '<hr>'; continue; }
      const h = trim.match(/^(#{1,4})\s+(.*)$/);
      if (h) { flushPara(); closeList(); html += '<h4 class="up-h l' + h[1].length + '">' + inlineMd(h[2]) + '</h4>'; continue; }
      const ul = line.match(/^(\s*)[-*+]\s+(.*)$/);
      if (ul) {
        flushPara();
        if (list !== 'ul') { closeList(); html += '<ul class="up-list">'; list = 'ul'; }
        const sub = ul[1].length >= 2 ? ' class="sub"' : '';
        html += '<li' + sub + '>' + inlineMd(ul[2]) + '</li>';
        continue;
      }
      const ol = line.match(/^(\s*)\d+[.)]\s+(.*)$/);
      if (ol) {
        flushPara();
        if (list !== 'ol') { closeList(); html += '<ol class="up-list">'; list = 'ol'; }
        html += '<li>' + inlineMd(ol[2]) + '</li>';
        continue;
      }
      closeList();
      para.push(trim);
    }
    if (code !== null) html += '<pre><code>' + esc(code.join('\n')) + '</code></pre>';
    flushPara(); closeList();
    return html || '<p class="upempty">Разработчик не приложил описание изменений — просто стало лучше.</p>';
  }
  function renderUpdateCard() {
    const info = S.update.info;
    if (!info || !info.available) { $('upCard').hidden = true; return; }
    const stat = S.update.status || {};
    const busy = !!stat.active;
    const errPhase = stat.phase === 'error';
    $('upTitle').textContent = 'Доступна версия v' + info.latest;
    const bits = ['v' + info.current + ' → v' + info.latest];
    const size = fmtBytes(info.asset_size); if (size) bits.push(size);
    if (info.published_at) bits.push(info.published_at);
    $('upMeta').textContent = bits.join(' · ');
    $('upTag').textContent = info.tag || ('v' + info.latest);
    if (S.update.notesVersion !== info.latest) {
      S.update.notesVersion = info.latest;
      $('upNotes').innerHTML = renderReleaseNotes(info.notes);
      $('upNotes').scrollTop = 0;
    }
    const errBox = $('upErr'), prog = $('upProg'), acts = $('upActs'), go = $('upGo');
    if (busy) {
      errBox.hidden = true; acts.hidden = true; prog.hidden = false;
      const phase = stat.phase || 'downloading';
      const total = stat.total || info.asset_size || 0;
      const dl = stat.downloaded || 0;
      let pct = Math.round((stat.progress || 0) * 100);
      if (phase === 'verifying' || phase === 'installing') pct = 100;
      $('upProgPct').textContent = pct + '%';
      $('upProgLabel').textContent = phase === 'downloading' ? 'Скачиваю обновление' : phase === 'verifying' ? 'Проверяю SHA-256' : 'Устанавливаю';
      $('upBarFill').style.width = Math.max(2, Math.min(100, pct)) + '%';
      let msg = stat.message || '';
      if (phase === 'downloading' && total > 0) msg = fmtBytes(dl) + ' из ' + fmtBytes(total) + ' · ' + (info.asset_name || 'установщик');
      $('upProgMsg').textContent = msg;
      $('upHint').textContent = phase === 'installing'
        ? 'Приложение сейчас закроется. После установки оно автоматически откроется уже новой версии — настройки, библиотека и моменты останутся на месте.'
        : 'Не закрывай приложение и не выключай интернет. После загрузки установщик проверит SHA-256 и запустится сам.';
      $('upClose').title = phase === 'installing' ? 'Закрыть уведомление' : 'Скрыть уведомление (обновление продолжится)';
    } else {
      prog.hidden = true; acts.hidden = false;
      $('upHint').textContent = 'Скачаю установщик с GitHub, проверю SHA-256 и тихо установлю. Приложение закроется и откроется уже новой версии.';
      $('upClose').title = 'Позже (Esc)';
      if (errPhase) {
        errBox.hidden = false; errBox.textContent = stat.error || 'Не удалось скачать обновление.';
      } else { errBox.hidden = true; errBox.textContent = ''; }
      const ready = !!(info.asset_url && info.checksum_url);
      go.disabled = !ready;
      $('upGoTxt').textContent = errPhase ? 'Повторить' : 'Обновить';
      if (!ready) {
        errBox.hidden = false;
        errBox.textContent = !info.asset_url
          ? 'В релизе нет установщика HAYLAYTCS-Setup.exe — обновление недоступно.'
          : 'В релизе нет SHA256SUMS.txt — обновление отменено из соображений безопасности.';
      }
    }
  }
  function renderUpdateUi() {
    const st = S.status || {};
    const info = S.update.info;
    const stat = S.update.status;
    const has = !!(info && info.available);
    const busy = !!(stat && stat.active);
    const checking = !!S.update.checkBusy;
    $('upCur').textContent = 'v' + (st.version || '0.16.0');
    $('upArr').hidden = !has;
    if (has) $('upNew').textContent = 'v' + info.latest;
    $('upDot').hidden = !has;
    $('upBox').classList.toggle('has', has);
    $('upBox').classList.toggle('checking', checking && !busy);
    $('upBox').classList.toggle('busy', busy);
    const act = $('upAct');
    if (checking && !busy) { act.disabled = true; $('upActTxt').textContent = 'Проверяю…'; }
    else if (busy) {
      act.disabled = true;
      const phase = stat.phase || 'downloading';
      const pct = Math.round((stat.progress || 0) * 100);
      $('upActTxt').textContent = phase === 'downloading' ? 'Загрузка ' + pct + '%' : phase === 'verifying' ? 'Проверка…' : 'Установка…';
    } else { act.disabled = false; $('upActTxt').textContent = has ? 'Обновить' : 'Проверить обновления'; }
    if (has) renderUpdateCard(); else $('upCard').hidden = true;
  }
  function openUpdateCard() {
    const info = S.update.info;
    if (!info || !info.available) return;
    $('upCard').hidden = false;
    renderUpdateCard();
  }
  function closeUpdateCard() {
    $('upCard').hidden = true;
    const info = S.update.info;
    if (info && info.available) {
      S.update.dismissed = info.latest;
      try { localStorage.setItem('hltc.upDismissed', info.latest); } catch (e) { /* ignore */ }
    }
  }
  async function checkForUpdates(manual) {
    if (S.update.checkBusy || (S.update.status && S.update.status.active)) return;
    S.update.checkBusy = true;
    renderUpdateUi();
    try {
      const info = await invoke('check_update');
      S.update.info = info || null;
      S.update.checkBusy = false;
      if (info && info.available) {
        renderUpdateUi();
        if (manual || S.update.dismissed !== info.latest) openUpdateCard();
        if (manual) toast('Доступно обновление v' + info.latest + ' — нажми «Обновить»');
      } else {
        renderUpdateUi();
        if (manual) {
          const cur = (S.status && S.status.version) || (info && info.current) || '';
          toast('У тебя последняя версия' + (cur ? ' v' + cur : ''));
        }
      }
    } catch (e) {
      S.update.checkBusy = false;
      renderUpdateUi();
      if (manual) toast('Не удалось проверить обновления: ' + cleanErr(e), true);
    }
  }
  function stopUpdatePolling() {
    if (S.update.pollTimer) { clearInterval(S.update.pollTimer); S.update.pollTimer = null; }
  }
  function applyUpdateStatus(stat) {
    S.update.status = stat || null;
    renderUpdateUi();
    if (stat && stat.active) startUpdatePolling();
    else {
      stopUpdatePolling();
      if (stat && stat.phase === 'error') {
        openUpdateCard();
        toast(stat.error || 'Не удалось обновить', true);
      }
    }
  }
  function startUpdatePolling() {
    if (S.update.pollTimer) return;
    S.update.pollTimer = setInterval(async () => {
      try {
        const st = await invoke('get_update_status');
        if (!st || !st.active) {
          stopUpdatePolling();
          S.update.status = st || null;
          renderUpdateUi();
          if (st && st.phase === 'error') {
            openUpdateCard();
            toast(st.error || 'Не удалось обновить', true);
          }
        } else {
          S.update.status = st;
          renderUpdateUi();
        }
      } catch (e) {
        stopUpdatePolling();
      }
    }, 280);
  }
  async function startUpdate() {
    const info = S.update.info;
    if (!info || !info.available) { checkForUpdates(true); return; }
    if (S.update.status && S.update.status.active) { openUpdateCard(); return; }
    if (S.job && S.job.state === 'running') { toast('Идёт нарезка — обновись после её окончания', true); return; }
    if (S.step === 'busy') { toast('Сначала дождись окончания анализа демки', true); return; }
    openUpdateCard();
    $('upGo').disabled = true;
    try {
      await invoke('start_update');
      const st = await invoke('get_update_status');
      applyUpdateStatus(st);
    } catch (e) {
      $('upGo').disabled = false;
      toast('Не удалось запустить обновление: ' + cleanErr(e), true);
    }
  }
  function setupUpdate() {
    try { S.update.dismissed = localStorage.getItem('hltc.upDismissed') || ''; } catch (e) { /* ignore */ }
    $('upVer').addEventListener('click', () => {
      const st = S.update.status;
      if (S.update.checkBusy || (st && st.active)) { openUpdateCard(); return; }
      if (S.update.info && S.update.info.available) openUpdateCard();
      else checkForUpdates(true);
    });
    $('upAct').addEventListener('click', () => {
      const st = S.update.status;
      if (st && st.active) { openUpdateCard(); return; }
      if (S.update.info && S.update.info.available) startUpdate();
      else checkForUpdates(true);
    });
    $('upClose').addEventListener('click', closeUpdateCard);
    $('upLater').addEventListener('click', closeUpdateCard);
    $('upGo').addEventListener('click', startUpdate);
    renderUpdateUi();
  }

  /* ---------------- rail / nav ---------------- */
  function onRailStep(k) {
    if (S.step === 'busy') { toast('Анализирую демку — секунду…'); return; }
    if (S.job && S.job.state === 'running' && k !== 3) { toast('Идёт нарезка — дождись окончания', true); return; }
    if (k === 1) { resetAll(); }
    else if (k === 2) {
      if (!S.info || !S.upload) { toast('Сначала закинь демку', true); return; }
      showStep('setup'); renderSetup();
    } else if (k === 3) {
      if (!S.job) { toast('Нарезки пока нет', true); return; }
      showStep('progress'); renderProgress(S.job);
    } else if (k === 4) {
      if (!S.job || S.job.state !== 'done') { toast('Готовых клипов пока нет', true); return; }
      showStep('done');
    }
  }
  document.querySelectorAll('.rail .step').forEach(el => el.addEventListener('click', () => onRailStep(+el.dataset.step)));
  $('railHome').addEventListener('click', () => onRailStep(1));
  $('railLib').addEventListener('click', () => {
    if (S.step === 'busy') { toast('Анализирую демку — секунду…'); return; }
    if (S.view === 'library') showView('cut'); else showView('library');
  });
  $('railMom').addEventListener('click', () => {
    if (S.step === 'busy') { toast('Анализирую демку — секунду…'); return; }
    if (S.view === 'moments') showView('cut'); else showView('moments');
  });
  $('jobPill').addEventListener('click', () => {
    if (!S.job) return;
    showStep('progress');
    renderProgress(S.job);
    updateJobPill();
  });
  $('btnQuit').addEventListener('click', async () => {
    if (S.job && S.job.state === 'running') { toast('Идёт нарезка — сначала дождись окончания', true); return; }
    if (!confirm('Закрыть HAYLAYTCS?')) return;
    try { await invoke('quit_app'); } catch (e) { /* ignore */ }
  });

  // тестовый хук для автотестов интерфейса
  window.__hltcTest = { analyzePath, state: S, invoke, showStep, showView, resetAll, openMoments, openMatchInSetup, libraryItems, startSingleCut, cutClipInfo, loadMoments, loadLibrary, openOutDirModal, openSettingsModal, closeSettingsModal, checkForUpdates, startUpdate, openUpdateCard, closeUpdateCard, renderReleaseNotes, renderDone, openClip, closeClip };

  boot();
})();
