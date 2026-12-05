// Windows tuşuna tek başına basılınca (Başlat menüsü yerine) bir işlev çağırır. Düşük seviyeli klavye kancası (WH_KEYBOARD_LL), koffi ile.
//
// Nasıl çalışır:
//  - Windows tuşunun basılması hep Windows'a geçer. Tuş basılıyken başka bir tuşa basılırsa (Win+E, Win+Shift+S...) "birleşik" sayılır ve hiç karışılmaz.
//  - Tuş başka tuş olmadan bırakılırsa bu bir "dokunuş"tur. Başlat menüsü bırakma anında açıldığı için gerçek "bırakma" olayı yutulur;
//    yerine tek bir SendInput çağrısıyla [boş tuş basıldı, boş tuş bırakıldı, Windows bırakıldı] gönderilir. Araya başka tuş girdiği için Başlat açılmaz.
//  - Kendi gönderdiğimiz olaylar dwExtraInfo = MARK ile işaretlenir ve kancada yok sayılır (döngü olmaz).
// Güvenlik: SendInput 3 olayı birden göndermezse gerçek "bırakma" olayı olduğu gibi Windows'a bırakılır (tuş takılı kalmaz). Her hatada tuş Windows'a geçer.
const MARK = 0x53504c54; // 'SPLT'
const VK_LWIN = 0x5b, VK_RWIN = 0x5c, VK_DUMMY = 0xe8; // 0xE8: atanmamış sanal tuş
const KEYEVENTF_KEYUP = 0x0002;

let K = null, api = null, hook = null, cb = null, onTap = null, winDown = false, combo = false;

function load() {
  if (api || process.platform !== 'win32') return api;
  try {
    K = require('koffi');
    const u = K.load('user32.dll'), k = K.load('kernel32.dll');
    const KBD = K.struct('SP_KBDLL', { vk: 'uint32', scan: 'uint32', flags: 'uint32', time: 'uint32', extra: 'uintptr_t' });
    const KI = K.struct('SP_KI', { wVk: 'uint16', wScan: 'uint16', dwFlags: 'uint32', time: 'uint32', extra: 'uintptr_t' });
    const INPUT = K.struct('SP_INPUT', { type: 'uint32', ki: KI, pad: K.array('uint8', 8) });
    if (K.sizeof(INPUT) !== 40 || K.sizeof(KBD) !== 24) throw new Error('struct size');
    api = {
      KBD, INPUT,
      Proc: K.proto('intptr_t __stdcall SP_KbdProc(int code, uintptr_t w, void *l)'),
      set: u.func('void *__stdcall SetWindowsHookExW(int id, SP_KbdProc *fn, void *mod, uint32_t tid)'),
      unset: u.func('bool __stdcall UnhookWindowsHookEx(void *h)'),
      next: u.func('intptr_t __stdcall CallNextHookEx(void *h, int code, uintptr_t w, void *l)'),
      send: u.func('uint32 __stdcall SendInput(uint32 n, SP_INPUT *inputs, int size)'),
      mod: k.func('void *__stdcall GetModuleHandleW(const char16_t *n)'),
    };
  } catch { api = null; }
  return api;
}

const ev = (vk, flags) => ({ type: 1, ki: { wVk: vk, wScan: 0, dwFlags: flags, time: 0, extra: MARK }, pad: [0, 0, 0, 0, 0, 0, 0, 0] });

// Gerçek "Windows bırakıldı" olayını yutup yerine maskeli dizi gönderir. Başarısız olursa false: olay olduğu gibi geçsin.
function swallowTap(vk) {
  try {
    const n = api.send(3, [ev(VK_DUMMY, 0), ev(VK_DUMMY, KEYEVENTF_KEYUP), ev(vk, KEYEVENTF_KEYUP)], K.sizeof(api.INPUT));
    return n === 3;
  } catch { return false; }
}

function onKey(code, w, l) {
  try {
    if (code === 0) {
      const e = K.decode(l, api.KBD);
      if (Number(e.extra) !== MARK) {
        const down = w === 0x100 || w === 0x104, up = w === 0x101 || w === 0x105;
        if (e.vk === VK_LWIN || e.vk === VK_RWIN) {
          if (down) { if (!winDown) { winDown = true; combo = false; } }
          else if (up) {
            const tap = winDown && !combo;
            winDown = false;
            if (tap && swallowTap(e.vk)) { setImmediate(() => { try { onTap && onTap(); } catch {} }); return 1; }
          }
        } else if (winDown && down) combo = true;
      }
    }
  } catch {}
  try { return api.next(hook, code, w, l); } catch { return 0; }
}

function start(fn) {
  onTap = fn;
  if (hook || !load()) return !!hook;
  try {
    winDown = false; combo = false;
    cb = K.register(onKey, K.pointer(api.Proc));
    hook = api.set(13, cb, api.mod(null), 0); // 13 = WH_KEYBOARD_LL
    if (!hook) { K.unregister(cb); cb = null; return false; }
    return true;
  } catch { hook = null; cb = null; return false; }
}

function stop() {
  try { if (hook) api.unset(hook); } catch {}
  try { if (cb) K.unregister(cb); } catch {}
  hook = null; cb = null; winDown = false; combo = false;
}

module.exports = { start, stop, active: () => !!hook };
