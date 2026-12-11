// Break window: countdown and actions for the running or upcoming break.
// The same page runs in the small window (warning, or a break that is not
// full screen) and in the full-screen windows (one per monitor). Full
// screen is not a strict mode: every button stays, Esc finishes early.
//
// Texts follow the interface language the backend sends with every state
// (`language`: en or ru, from the language setting in config.json).
const tauri = window.__TAURI__;
const invoke = tauri ? tauri.invoke : null;
const $ = (id) => document.getElementById(id);

const TEXTS = {
  en: {
    micro: 'Micro break', short: 'Short break', long: 'Long break',
    soon: (name) => `${name} soon`,
    rest: 'Look away from the screen, stand up, stretch.',
    left: (n) => `Can be postponed ${n} more time(s).`,
    none: 'No break due', title: 'Break',
    start: 'Start now', finish: 'Finish', postpone: 'Postpone', skip: 'Skip',
    esc: 'Esc finishes the break early',
    tips: [
      'Look at something far away and let your eyes relax.',
      'Stand up, roll your shoulders, take a few slow breaths.',
      'Get a glass of water.',
      'Walk around the room for a minute.',
      'Close your eyes and breathe out slowly.',
    ],
  },
  ru: {
    micro: 'Микропауза', short: 'Короткий перерыв', long: 'Длинный перерыв',
    soon: (name) => `Скоро: ${name.toLowerCase()}`,
    rest: 'Отведите взгляд от экрана, встаньте, потянитесь.',
    left: (n) => `Отложить можно ещё раз: ${n}.`,
    none: 'Перерывов не запланировано', title: 'Перерыв',
    start: 'Начать сейчас', finish: 'Завершить', postpone: 'Отложить', skip: 'Пропустить',
    esc: 'Esc завершает перерыв досрочно',
    tips: [
      'Посмотрите вдаль и дайте глазам отдохнуть.',
      'Встаньте, разомните плечи, сделайте несколько медленных вдохов.',
      'Выпейте стакан воды.',
      'Пройдитесь по комнате минуту.',
      'Закройте глаза и медленно выдохните.',
    ],
  },
};
let T = TEXTS.en;

// Theme follows the main window's choice (same origin).
function lightTheme() {
  let p = null;
  try { p = window.localStorage.getItem('lac.theme'); } catch (e) { /* no storage */ }
  if (p === 'light') return true;
  if (p === 'dark') return false;
  return !(window.matchMedia && window.matchMedia('(prefers-color-scheme: dark)').matches);
}

let state = null;
let lastMode = null;
let tipIndex = 0;

function clock(secs) {
  const s = Math.max(0, secs | 0);
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
}

function play(key) {
  if (!key || !state || !state.sounds) return;
  // Several full-screen windows show the same break: only one plays.
  if (tauri && tauri.window && /^break-full-\d+$/.test(tauri.window.getCurrent().label)) return;
  const audio = new Audio(`sounds/${key}.mp3`);
  audio.play().catch(() => {});
}

function setLanguage(lang) {
  const next = TEXTS[lang] || TEXTS.en;
  if (next === T && document.documentElement.lang === (lang || 'en')) return;
  T = next;
  document.documentElement.lang = TEXTS[lang] ? lang : 'en';
  document.title = T.title;
  for (const id of ['start', 'finish', 'postpone', 'skip']) $(id).textContent = T[id];
}

function render(s) {
  state = s;
  setLanguage(s.language);
  const cur = s.current;
  const up = s.upcoming;
  const mode = cur ? 'break' : up && up.warned ? 'warning' : 'none';
  if (mode !== lastMode) {
    if (mode === 'break') play('break-start');
    if (mode === 'warning') play('break-warning');
    if (mode === 'break') tipIndex = Math.floor(Math.random() * T.tips.length);
    lastMode = mode;
  }
  const full = !!(cur && s.fullscreen && s.fullscreen[cur.kind]);
  document.body.classList.toggle('fs', full);
  document.body.classList.toggle('light', full && lightTheme());
  const left = cur ? cur.postpones_left : up ? up.postpones_left : 0;
  $('start').hidden = mode !== 'warning';
  $('finish').hidden = mode !== 'break';
  $('postpone').disabled = mode === 'none' || left === 0;
  $('postpone').hidden = full && left === 0;
  $('skip').disabled = mode === 'none';
  $('hint').textContent = full ? T.esc : '';
  if (cur) {
    $('title').textContent = T[cur.kind];
    $('clock').textContent = clock(cur.remaining_secs);
    $('note').textContent = full ? T.tips[tipIndex % T.tips.length] : T.rest;
    const total = Math.max(1, cur.duration_secs);
    $('bar').firstElementChild.style.width = `${Math.min(100, ((total - cur.remaining_secs) / total) * 100)}%`;
  } else if (up) {
    $('title').textContent = T.soon(T[up.kind]);
    $('clock').textContent = clock(up.starts_in_secs);
    $('note').textContent = left > 0 ? T.left(left) : '';
  } else {
    $('title').textContent = T.none;
    $('clock').textContent = '-';
    $('note').textContent = '';
  }
}

async function act(cmd, args) {
  if (!invoke) return;
  try {
    render(await invoke(cmd, args || {}));
  } catch (err) {
    $('note').textContent = String(err);
  }
}

$('start').addEventListener('click', () => {
  if (state && state.upcoming) act('start_break_now', { kind: state.upcoming.kind });
});
$('finish').addEventListener('click', () => act('finish_break'));
$('postpone').addEventListener('click', () => act('postpone_break'));
$('skip').addEventListener('click', () => act('skip_break'));
// Esc behaves like "Finish" while a break runs.
document.addEventListener('keydown', (e) => {
  if (e.key === 'Escape' && state && state.current) {
    e.preventDefault();
    act('finish_break');
  }
});

if (tauri) {
  tauri.event.listen('break-state', (e) => render(e.payload));
  tauri.event.listen('break-ended', (e) => play(e.payload.sound));
  invoke('get_break_state').then(render).catch(() => {});
}
