'use strict';

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const REPO_URL = 'https://github.com/Cesarscc/tonada';
const MAX_PARALLEL = 2;
const UPDATE_EVERY = 3 * 24 * 3600; // buscar versión nueva de yt-dlp cada 3 días

const FORMATS = {
  mp3: {
    label: 'MP3',
    hint: 'Funciona en cualquier reproductor, celular o auto. Se convierte a 320 kbps.',
  },
  m4a: {
    label: 'M4A',
    hint: 'El audio AAC que entrega YouTube, sin volver a comprimirlo. Ideal para iPhone y Apple Music.',
  },
  original: {
    label: 'Original',
    hint: 'El mejor audio que da YouTube (casi siempre Opus de ~160 kbps), tal cual. Algunos reproductores antiguos no abren archivos .opus.',
  },
  flac: {
    label: 'FLAC',
    hint: 'Formato sin pérdida. No suena mejor que el original de YouTube, pero sirve si tu programa pide FLAC. Archivos grandes.',
  },
  wav: {
    label: 'WAV',
    hint: 'Sin compresión, para editar en programas de audio. Archivos muy grandes y sin portada.',
  },
};

const COMPONENTS = {
  'yt-dlp': { name: 'yt-dlp', what: 'lee YouTube' },
  ffmpeg: { name: 'FFmpeg', what: 'convierte el audio' },
  deno: { name: 'Deno', what: 'lo pide YouTube' },
};

const ICONS = {
  x: '<svg viewBox="0 0 24 24"><path d="M6 6l12 12M18 6L6 18"/></svg>',
  folder: '<svg viewBox="0 0 24 24"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2Z"/></svg>',
  retry: '<svg viewBox="0 0 24 24"><path d="M4 12a8 8 0 1 0 2.4-5.7M4 4v4h4"/></svg>',
};

const ACTIVE = ['queued', 'starting', 'downloading', 'processing'];

const state = {
  settings: null,
  tools: null,
  info: null,
  selected: new Set(),
  queue: [],
  running: 0,
  busy: false,
  updating: null, // promesa mientras se actualiza yt-dlp
};

// ---------- Utilidades ----------
const $ = (id) => document.getElementById(id);

function el(tag, cls, text) {
  const node = document.createElement(tag);
  if (cls) node.className = cls;
  if (text != null) node.textContent = text;
  return node;
}

const nf = new Intl.NumberFormat('es', { maximumFractionDigits: 1 });

function fmtBytes(bytes) {
  if (bytes == null || !Number.isFinite(bytes)) return '';
  const units = ['B', 'KB', 'MB', 'GB'];
  let i = 0;
  while (bytes >= 1024 && i < units.length - 1) {
    bytes /= 1024;
    i++;
  }
  return `${nf.format(bytes)} ${units[i]}`;
}

function fmtTime(seconds) {
  if (seconds == null || !Number.isFinite(seconds)) return '';
  const s = Math.round(seconds);
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const pad = (n) => String(n).padStart(2, '0');
  return h ? `${h}:${pad(m)}:${pad(s % 60)}` : `${m}:${pad(s % 60)}`;
}

let toastTimer;
function toast(message, kind = '') {
  const t = $('toast');
  t.textContent = message;
  t.className = `toast ${kind}`;
  t.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => (t.hidden = true), kind === 'error' ? 8000 : 3500);
}

function newId() {
  if (crypto.randomUUID) return crypto.randomUUID();
  return `${Date.now().toString(36)}-${Math.random().toString(36).slice(2)}`;
}

function looksLikeUrl(text) {
  return /^(https?:\/\/|www\.|youtu|m\.youtube|music\.youtube)/i.test(text.trim());
}

function hasVideoAndList(text) {
  try {
    const url = new URL(/^https?:/i.test(text) ? text : `https://${text}`);
    return url.searchParams.has('v') && url.searchParams.has('list');
  } catch {
    return false;
  }
}

function thumb(src) {
  const img = el('img', 'thumb');
  img.alt = '';
  img.loading = 'lazy';
  img.referrerPolicy = 'no-referrer';
  img.onerror = () => img.classList.add('broken');
  if (src) img.src = src;
  else img.classList.add('broken');
  return img;
}

function iconButton(icon, title, onClick) {
  const b = el('button', 'icon-btn');
  b.type = 'button';
  b.title = title;
  b.setAttribute('aria-label', title);
  b.innerHTML = ICONS[icon];
  b.addEventListener('click', onClick);
  return b;
}

// ---------- Ajustes ----------
async function saveSettings() {
  try {
    await invoke('save_settings', { settings: state.settings });
  } catch (e) {
    toast(String(e), 'error');
  }
}

function applySettings() {
  const s = state.settings;
  $('format').value = FORMATS[s.format] ? s.format : 'mp3';
  $('format-hint').textContent = FORMATS[$('format').value].hint;
  $('btn-folder').textContent = s.outDir;
  $('btn-folder').title = `${s.outDir}\n(clic para cambiar)`;
  $('set-folder').textContent = s.outDir;
  $('set-cover').checked = s.embedCover;
  $('set-square').checked = s.squareCover;
  $('set-square').disabled = !s.embedCover;
  $('set-playlist-folder').checked = s.playlistFolder;
}

async function chooseFolder() {
  try {
    const path = await invoke('pick_folder', { current: state.settings.outDir });
    if (path) {
      state.settings.outDir = path;
      applySettings();
      saveSettings();
    }
  } catch (e) {
    toast(String(e), 'error');
  }
}

function renderTools() {
  const t = state.tools;
  if (!t) return;
  const parts = [
    t.ytdlpVersion ? `yt-dlp ${t.ytdlpVersion}` : 'yt-dlp: falta',
    t.ffmpeg ? 'FFmpeg ✓' : 'FFmpeg: falta',
    t.deno ? 'Deno ✓' : 'Deno: falta',
  ];
  $('set-tools').textContent = parts.join(' · ');
}

// ---------- Primera vez ----------
async function checkTools() {
  try {
    state.tools = await invoke('tools_status');
  } catch {
    state.tools = { missing: Object.keys(COMPONENTS) };
  }
  if (state.tools.missing.length) {
    await runSetup(state.tools.missing);
  } else {
    autoUpdate();
  }
  renderTools();
}

async function runSetup(missing) {
  $('setup').hidden = false;
  $('setup-error').hidden = true;
  $('setup-retry').hidden = true;
  const list = $('setup-list');
  list.replaceChildren();
  for (const id of missing) {
    const c = COMPONENTS[id] ?? { name: id, what: '' };
    const row = el('div', 'setup-row');
    row.dataset.component = id;
    const head = el('div', 'setup-row-head');
    head.append(el('strong', null, c.name), el('span', 'muted', `· ${c.what}`), el('span', 'setup-state muted', 'En espera'));
    const bar = el('div', 'bar');
    bar.append(el('span'));
    row.append(head, bar);
    list.append(row);
  }
  try {
    state.tools = await invoke('install_tools');
    if (state.tools.missing.length) throw new Error(`Siguen faltando: ${state.tools.missing.join(', ')}`);
    $('setup').hidden = true;
    state.settings.ytdlpCheckedAt = Math.floor(Date.now() / 1000);
    saveSettings();
    toast('Todo listo. Ya puedes descargar música.', 'ok');
    $('query').focus();
  } catch (e) {
    $('setup-error').textContent = `${e} Revisa tu conexión a internet y vuelve a intentarlo.`;
    $('setup-error').hidden = false;
    $('setup-retry').hidden = false;
  }
}

function onSetupProgress({ payload: p }) {
  const row = document.querySelector(`.setup-row[data-component="${CSS.escape(p.component)}"]`);
  if (!row) return;
  const label = row.querySelector('.setup-state');
  const fill = row.querySelector('.bar > span');
  if (p.stage === 'downloading') {
    const pct = p.total ? (p.downloaded / p.total) * 100 : null;
    row.classList.toggle('indeterminate', pct == null);
    if (pct != null) fill.style.width = `${pct}%`;
    label.textContent = p.total ? `${fmtBytes(p.downloaded)} de ${fmtBytes(p.total)}` : fmtBytes(p.downloaded);
  } else if (p.stage === 'extracting') {
    row.classList.add('indeterminate');
    label.textContent = 'Descomprimiendo…';
  } else if (p.stage === 'done') {
    row.classList.remove('indeterminate');
    row.classList.add('done');
    fill.style.width = '100%';
    label.textContent = 'Listo ✓';
  }
}

// ---------- Actualizar yt-dlp ----------
function autoUpdate() {
  const now = Math.floor(Date.now() / 1000);
  if (now - (state.settings.ytdlpCheckedAt || 0) >= UPDATE_EVERY) updateYtdlp(false);
}

function updateYtdlp(manual) {
  if (state.updating) return state.updating;
  const btn = $('btn-update');
  btn.disabled = true;
  btn.textContent = 'Buscando…';
  state.updating = (async () => {
    try {
      const message = await invoke('update_ytdlp');
      state.settings.ytdlpCheckedAt = Math.floor(Date.now() / 1000);
      saveSettings();
      if (manual || message.includes('actualizado')) toast(message, 'ok');
      state.tools = await invoke('tools_status');
      renderTools();
    } catch (e) {
      if (manual) toast(`No se pudo actualizar: ${e}`, 'error');
    } finally {
      btn.disabled = false;
      btn.textContent = 'Buscar actualización';
      state.updating = null;
      pump();
    }
  })();
  return state.updating;
}

// ---------- Búsqueda ----------
async function search(query, playlist = false) {
  query = query.trim();
  if (!query || state.busy) return;
  state.busy = true;
  const btn = $('btn-search');
  btn.disabled = true;
  btn.classList.add('loading');
  try {
    if (state.updating) await state.updating;
    const info = await invoke('fetch_info', { query, playlist });
    state.info = info;
    state.selected = new Set(info.kind === 'search' ? [] : info.entries.map((e) => e.id));
    renderResults(!playlist && hasVideoAndList(query) ? query : null);
    if (playlist && info.kind === 'video') {
      toast('YouTube no entregó esa lista (las listas «Mix» automáticas a veces no se pueden leer). Puedes bajar esta canción.');
    }
  } catch (e) {
    state.info = null;
    $('results').hidden = true;
    toast(String(e), 'error');
  } finally {
    state.busy = false;
    btn.disabled = false;
    btn.classList.remove('loading');
  }
}

function renderResults(fullListQuery) {
  const info = state.info;
  const n = info.entries.length;
  $('results').hidden = false;
  // Con un solo video, la fila ya muestra título y canal.
  document.querySelector('.results-heading').hidden = info.kind === 'video';
  $('results-title').textContent = info.title;

  let sub;
  if (info.kind === 'video') {
    const e = info.entries[0];
    sub = [e.channel, fmtTime(e.duration)].filter(Boolean).join(' · ');
  } else if (info.kind === 'playlist') {
    sub = [`${n} ${n === 1 ? 'canción' : 'canciones'}`, info.channel].filter(Boolean).join(' · ');
  } else {
    sub = 'Marca las canciones que quieras descargar.';
  }
  $('results-sub').textContent = sub;

  const fullBtn = $('btn-full-list');
  fullBtn.hidden = !fullListQuery;
  fullBtn.onclick = () => search(fullListQuery, true);

  $('check-all-wrap').hidden = n < 2;
  const list = $('entries');
  list.classList.toggle('single', info.kind === 'video');
  list.replaceChildren(...info.entries.map(entryRow));
  updateSelection();
}

function entryRow(entry) {
  const li = el('li', 'entry');
  li.dataset.id = entry.id;
  const cb = el('input');
  cb.type = 'checkbox';
  cb.checked = state.selected.has(entry.id);
  cb.addEventListener('change', () => {
    if (cb.checked) state.selected.add(entry.id);
    else state.selected.delete(entry.id);
    updateSelection();
  });
  li.addEventListener('click', (ev) => {
    if (ev.target === cb || state.info?.kind === 'video') return;
    cb.checked = !cb.checked;
    cb.dispatchEvent(new Event('change'));
  });
  const text = el('div', 'entry-text');
  text.append(
    el('div', 'entry-title', entry.title),
    el('div', 'entry-meta muted', [entry.channel, fmtTime(entry.duration)].filter(Boolean).join(' · ')),
  );
  li.append(cb, thumb(entry.thumbnail), text);
  return li;
}

function updateSelection() {
  const total = state.info?.entries.length ?? 0;
  const n = state.selected.size;
  const btn = $('btn-download');
  btn.disabled = n === 0;
  btn.textContent = n > 1 ? `Descargar ${n} canciones` : 'Descargar';
  const all = $('check-all');
  all.checked = total > 0 && n === total;
  all.indeterminate = n > 0 && n < total;
  for (const li of $('entries').children) li.classList.toggle('selected', state.selected.has(li.dataset.id));
}

// ---------- Cola de descargas ----------
function enqueueSelected() {
  const info = state.info;
  if (!info) return;
  const entries = info.entries.filter((e) => state.selected.has(e.id));
  if (!entries.length) return;
  const subfolder = info.kind === 'playlist' && state.settings.playlistFolder ? info.title : null;
  for (const entry of entries) {
    const job = {
      id: newId(),
      entry,
      format: state.settings.format,
      subfolder,
      status: 'queued',
      file: null,
      error: null,
    };
    state.queue.push(job);
    $('queue').append(jobRow(job));
  }
  renderQueueMeta();
  toast(entries.length > 1 ? `${entries.length} canciones en la cola` : 'Agregada a la cola', 'ok');

  if (info.kind === 'search') {
    state.selected.clear();
    for (const cb of $('entries').querySelectorAll('input[type="checkbox"]')) cb.checked = false;
    updateSelection();
  } else {
    state.info = null;
    $('results').hidden = true;
    $('query').value = '';
  }
  $('query').focus();
  pump();
}

function jobRow(job) {
  const li = el('li', 'job');
  li.id = `job-${job.id}`;
  const main = el('div', 'job-main');
  const bar = el('div', 'bar');
  bar.append(el('span'));
  main.append(el('div', 'job-title', job.entry.title), el('div', 'job-meta muted'), bar);
  li.append(thumb(job.entry.thumbnail), main, el('div', 'job-actions'));
  updateJob(job, li);
  return li;
}

function updateJob(job, li = document.getElementById(`job-${job.id}`)) {
  if (!li) return;
  li.dataset.status = job.status;
  const label = FORMATS[job.format]?.label ?? job.format;
  let text = '';
  let pct = 0;
  switch (job.status) {
    case 'queued':
      text = 'En cola';
      break;
    case 'starting':
      text = 'Preparando…';
      break;
    case 'downloading': {
      pct = job.total ? Math.min(100, (job.downloaded / job.total) * 100) : 0;
      const parts = [`Descargando ${Math.floor(pct)} %`];
      if (job.speed) parts.push(`${fmtBytes(job.speed)}/s`);
      if (job.eta > 0) parts.push(`quedan ${fmtTime(job.eta)}`);
      text = parts.join(' · ');
      break;
    }
    case 'processing':
      text = ['mp3', 'flac', 'wav'].includes(job.format) ? `Convirtiendo a ${label}…` : 'Guardando…';
      pct = 100;
      break;
    case 'done':
      text = 'Listo';
      pct = 100;
      break;
    case 'error':
      text = job.error || 'Error';
      break;
    case 'cancelled':
      text = 'Cancelada';
      break;
  }
  li.querySelector('.job-meta').textContent = `${label} · ${text}`;
  li.querySelector('.bar > span').style.width = `${pct}%`;

  const actions = li.querySelector('.job-actions');
  const key = ACTIVE.includes(job.status) ? 'active' : job.status;
  if (actions.dataset.key === key) return;
  actions.dataset.key = key;
  actions.replaceChildren();
  if (key === 'active') {
    actions.append(iconButton('x', 'Cancelar', () => cancelJob(job)));
  } else if (key === 'done') {
    if (job.file) {
      actions.append(
        iconButton('folder', 'Mostrar en la carpeta', () =>
          invoke('reveal_file', { path: job.file }).catch((e) => toast(String(e), 'error')),
        ),
      );
    }
    actions.append(iconButton('x', 'Quitar de la lista', () => removeJob(job)));
  } else {
    actions.append(
      iconButton('retry', 'Reintentar', () => retryJob(job)),
      iconButton('x', 'Quitar de la lista', () => removeJob(job)),
    );
  }
}

function renderQueueMeta() {
  $('queue-empty').hidden = state.queue.length > 0;
  $('btn-clear').hidden = !state.queue.some((j) => !ACTIVE.includes(j.status));
  const active = state.queue.filter((j) => ACTIVE.includes(j.status)).length;
  $('queue-count').textContent = active ? `· ${active} pendiente${active === 1 ? '' : 's'}` : '';
}

function pump() {
  if (!state.updating) {
    while (state.running < MAX_PARALLEL) {
      const job = state.queue.find((j) => j.status === 'queued');
      if (!job) break;
      runJob(job);
    }
  }
  renderQueueMeta();
}

async function runJob(job) {
  job.status = 'starting';
  state.running++;
  updateJob(job);
  const s = state.settings;
  try {
    const result = await invoke('download', {
      req: {
        id: job.id,
        url: job.entry.url,
        format: job.format,
        outDir: s.outDir,
        subfolder: job.subfolder,
        embedCover: s.embedCover,
        squareCover: s.squareCover,
      },
    });
    job.status = 'done';
    job.file = result.file;
  } catch (e) {
    const message = String(e);
    if (message === 'cancelado') {
      job.status = 'cancelled';
    } else {
      job.status = 'error';
      job.error = message;
    }
  } finally {
    state.running--;
    updateJob(job);
    pump();
  }
}

function onDownloadProgress({ payload: p }) {
  const job = state.queue.find((j) => j.id === p.id);
  if (!job || !['starting', 'downloading', 'processing'].includes(job.status)) return;
  if (p.stage === 'downloading') {
    if (job.status === 'processing') return;
    Object.assign(job, { status: 'downloading', downloaded: p.downloaded, total: p.total, speed: p.speed, eta: p.eta });
  } else {
    job.status = 'processing';
  }
  updateJob(job);
}

async function cancelJob(job) {
  if (job.status === 'queued') {
    job.status = 'cancelled';
    updateJob(job);
    renderQueueMeta();
    return;
  }
  try {
    await invoke('cancel_download', { id: job.id });
  } catch (e) {
    toast(String(e), 'error');
  }
}

function retryJob(job) {
  Object.assign(job, { status: 'queued', error: null, downloaded: null, total: null, speed: null, eta: null });
  updateJob(job);
  pump();
}

function removeJob(job) {
  state.queue = state.queue.filter((j) => j !== job);
  document.getElementById(`job-${job.id}`)?.remove();
  renderQueueMeta();
}

function clearFinished() {
  for (const job of state.queue.filter((j) => !ACTIVE.includes(j.status))) removeJob(job);
}

// ---------- Inicio ----------
function bindUi() {
  $('search-form').addEventListener('submit', (ev) => {
    ev.preventDefault();
    search($('query').value);
  });
  $('query').addEventListener('paste', () =>
    setTimeout(() => {
      const value = $('query').value;
      if (looksLikeUrl(value)) search(value);
    }, 0),
  );
  $('check-all').addEventListener('change', (ev) => {
    state.selected = new Set(ev.target.checked ? state.info.entries.map((e) => e.id) : []);
    for (const li of $('entries').children) li.querySelector('input').checked = ev.target.checked;
    updateSelection();
  });
  $('format').addEventListener('change', () => {
    state.settings.format = $('format').value;
    applySettings();
    saveSettings();
  });
  $('btn-download').addEventListener('click', enqueueSelected);
  $('btn-clear').addEventListener('click', clearFinished);
  $('btn-folder').addEventListener('click', chooseFolder);
  $('set-folder-btn').addEventListener('click', chooseFolder);
  $('btn-open-folder').addEventListener('click', () =>
    invoke('open_folder', { path: state.settings.outDir }).catch((e) => toast(String(e), 'error')),
  );
  $('btn-settings').addEventListener('click', () => $('settings').showModal());
  $('btn-update').addEventListener('click', () => updateYtdlp(true));
  $('btn-github').addEventListener('click', () => invoke('open_link', { url: REPO_URL }).catch(() => {}));
  $('setup-retry').addEventListener('click', checkTools);

  const toggles = { 'set-cover': 'embedCover', 'set-square': 'squareCover', 'set-playlist-folder': 'playlistFolder' };
  for (const [id, key] of Object.entries(toggles)) {
    $(id).addEventListener('change', () => {
      state.settings[key] = $(id).checked;
      applySettings();
      saveSettings();
    });
  }
}

async function init() {
  bindUi();
  await listen('setup-progress', onSetupProgress);
  await listen('download-progress', onDownloadProgress);
  state.settings = await invoke('load_settings');
  applySettings();
  renderQueueMeta();
  await checkTools();
}

init().catch((e) => toast(`No se pudo iniciar: ${e}`, 'error'));
