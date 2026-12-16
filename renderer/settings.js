const $ = (id) => document.getElementById(id);
const on = $('on'), token = $('token'), state = $('state'), win = $('win');
let S = null, probeT = 0;

async function probe() {
  if (!S || !on.checked) return;
  const found = await api.probe();
  state.classList.toggle('ok', found);
  state.querySelector('span').textContent = found ? S.dbFound : S.dbMissing;
}

function paint() {
  state.hidden = $('tokenRow').hidden = !on.checked;
  probe();
}

async function load() {
  const c = await api.get();
  S = c.strings;
  document.title = S.settingsTitle;
  $('heading').textContent = S.dbHeading;
  $('toggle').textContent = S.dbToggle;
  $('desc').textContent = S.dbDesc;
  $('tokenLabel').textContent = S.dbToken;
  $('tokenHint').textContent = S.dbTokenHint;
  on.checked = c.dynamicBar;
  token.value = c.dynamicBarToken || '';
  // Windows key option: Windows only
  $('winSection').hidden = api.platform !== 'win32';
  $('keysHeading').textContent = S.keysHeading;
  $('winToggle').textContent = S.winToggle;
  $('winDesc').textContent = S.winDesc;
  $('hubHeading').textContent = S.hubHeading;
  $('hubToggle').textContent = S.hubToggle;
  $('hubDesc').textContent = S.hubDesc;
  $('hub').checked = !!c.hubEmbed;
  win.checked = c.winKey;
  paintWin(c.winKeyActive);
  paint();
}

function paintWin(active) {
  const bad = win.checked && !active;
  $('winState').hidden = !bad;
  if (bad) $('winState').querySelector('span').textContent = S.winInactive;
}

$('hub').addEventListener('change', () => api.set({ hubEmbed: $('hub').checked }));
on.addEventListener('change', () => { api.set({ dynamicBar: on.checked }); paint(); });
win.addEventListener('change', async () => {
  await api.set({ winKey: win.checked });
  const c = await api.get();
  paintWin(c.winKeyActive);
});
token.addEventListener('input', () => {
  api.set({ dynamicBarToken: token.value });
  clearTimeout(probeT);
  probeT = setTimeout(probe, 500);
});
api.onLang(load);
load();
