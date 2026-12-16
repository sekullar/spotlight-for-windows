// Generates the expected results of the 1.x JavaScript (main.js) for the Rust tests.
//   node gen.js <path to main.js> <path to index.json> <path to usage.json> <out dir>
// The functions are cut out of main.js and run unchanged, so the fixtures always come from the real 1.x code.
const fs = require('fs');
const path = require('path');
const vm = require('vm');

const [mainJs, indexJson, usageJson, outDir] = process.argv.slice(2);
const src = fs.readFileSync(mainJs, 'utf8');

function slice(startRe, endRe) {
  const a = src.search(startRe);
  if (a < 0) throw new Error('start not found: ' + startRe);
  const rest = src.slice(a);
  const m = rest.search(endRe);
  if (m < 0) throw new Error('end not found: ' + endRe);
  return rest.slice(0, m);
}

const code = [
  slice(/const norm = /, /\nconst EXT/),
  slice(/function score\(/, /\n\/\/ \[kind, key in strings.groups/),
  slice(/const GROUPS = /, /\n\/\/ ---- Window/),
].join('\n');

const index = JSON.parse(fs.readFileSync(indexJson, 'utf8'));
const usage = fs.existsSync(usageJson) ? JSON.parse(fs.readFileSync(usageJson, 'utf8')) : {};
const T = () => ({
  groups: { calc: 'calc', cmd: 'cmd', top: 'top', apps: 'apps', folders: 'folders', docs: 'docs', images: 'images', audio: 'audio', videos: 'videos', other: 'other', web: 'web' },
  cmdQuit: 'quit', cmdRescan: 'rescan', copyHint: 'copy', webSearch: '{q}',
});
const ctx = { path, index: [], usage, T, console };
vm.createContext(ctx);
vm.runInContext(code + '\nthis.norm = norm; this.score = score; this.tryCalc = tryCalc; this.search = search;', ctx);
for (const it of index) it._n = ctx.norm(it.name);
ctx.index = index;
vm.runInContext('index = this.index', ctx);

// ---- pure functions (synthetic, safe to commit) ----
const names = ['chrome', 'google chrome', 'my-chrome', 'xchromex', 'visual studio code', 'calculator', 'hesap makinesi', 'istanbul', 'çıkış', 'epic games launcher', 'notes.txt', 'a', 'ab', 'foto_2024.png'];
const queries = ['c', 'ch', 'chrome', 'chr', 'vsc', 'vs', 'cal', 'hesap', 'ist', 'cikis', 'epic', 'launcher', 'txt', 'png', 'zz', 'ee', 'gl', 'mkn', 'foto', '2024'];
const scoreCases = [];
for (const n of names) for (const q of queries) scoreCases.push({ n: ctx.norm(n), q: ctx.norm(q), v: ctx.score(ctx.norm(n), ctx.norm(q)) });

const normCases = ['ÇIKIŞ', 'İstanbul', 'Şu Ğüzel ö', 'café', 'Résumé', 'ıİiI', 'ABC', ''].map((s) => ({ s, v: ctx.norm(s) }));

const calcQs = ['12*8+4', '2^10', '(1+2)*3', '1,5+1', '50%', '10 x 3', '12', '-5', 'abc+1', '1+', '-2^2', '0.1+0.2', '3 ÷ 4', '2**3', '7 / 2', '100 - 1', '(2+3)%', '5%3', '1.5.2', '.5+.5', '5.+1', '--2+1', '2^-1', '2^3^2', '10%+1', '1e3+1', ' 4 * 4 ', '8/0', '0/0', '999999999999*999999999999'];
const calcCases = calcQs.map((q) => {
  const v = ctx.tryCalc(q);
  return { q, v: v === null ? null : v, s: v === null ? null : String(v) };
});

fs.mkdirSync(outDir, { recursive: true });
fs.writeFileSync(path.join(outDir, 'js_pure.json'), JSON.stringify({ score: scoreCases, norm: normCases, calc: calcCases }, null, 1));

// ---- the whole search on the real index (private, not committed) ----
const pick = (arr, i) => arr[i % arr.length];
const qs = new Set(['chrome', 'vs', 'calc', 'doc', 'foto', 'müzik', 'zz', 'a', 'setup', 'pdf', 'istanbul', 'game', 'dis', 'x', 'quit', 'rescan', '12*8+4', 'tara', 'yeniden tara', 'EXIT']);
for (let i = 0; i < index.length && qs.size < 160; i += Math.max(1, Math.floor(index.length / 70))) {
  const n = ctx.norm(index[i].name);
  qs.add(n.slice(0, 3));
  qs.add(n.slice(0, Math.max(2, Math.ceil(n.length / 2))));
  qs.add(n.replace(/[aeiou ]/g, '').slice(0, 4));
}
const cases = [];
for (const q of qs) {
  if (!q.trim()) continue;
  const r = ctx.search(q).map((x) => ({ group: x.group, kind: x.kind, name: x.name, path: x.path || null, sub: x.sub || null, top: !!x.top }));
  cases.push({ q, r });
}
fs.writeFileSync(path.join(outDir, 'js_search.json'), JSON.stringify({ items: index.map(({ name, path: p, kind }) => ({ name, path: p, kind })), usage, cases }));
console.log(`score ${scoreCases.length}, norm ${normCases.length}, calc ${calcCases.length}, search ${cases.length} queries over ${index.length} items`);
