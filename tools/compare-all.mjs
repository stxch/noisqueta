// Gera os quadros nativos de tools/cases.json para os 4 temas e compara com os
// do web (snapshots/<tema>-<caso>-web.png, gerados por __pulsoCases() em
// tools/ref-web.html). Uso: node tools/compare-all.mjs
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
process.chdir(root);
const rel = 'C:/dev/pulso-target/release/pulso.exe', dbg = 'C:/dev/pulso-target/debug/pulso.exe';
const exe = fs.existsSync(rel) && fs.statSync(rel).mtimeMs > (fs.existsSync(dbg) ? fs.statSync(dbg).mtimeMs : 0) ? rel : dbg;
const cases = JSON.parse(fs.readFileSync('tools/cases.json', 'utf8'));
const trCases = JSON.parse(fs.readFileSync('tools/tr-cases.json', 'utf8'));
let worst = 0;
function run(name, theme, c) {
  const a = ['--snapshot', '--theme', theme, '--size', '1280x720', '--out', `snapshots/${name}-native.png`];
  for (const k of ['t', 'b', 'm', 'h', 'beat', 'sn', 'sc', 'bc', 'hue', 'rot']) a.push('--' + k, String(c[k]));
  if (c.image) a.push('--image', c.image);
  if (c.from) a.push('--from', c.from, '--mode', String(c.mode), '--p', String(c.p));
  if (c.ms) a.push('--ms', Object.entries(c.ms).map(([k, v]) => `${k}=${v}`).join(','));
  execFileSync(exe, a, { stdio: 'ignore' });
  const out = execFileSync(exe, ['--compare', `snapshots/${name}-native.png`, `snapshots/${name}-web.png`, `snapshots/${name}-diff.png`]).toString();
  const num = re => parseFloat(out.match(re)[1]);
  const med = num(/canal: ([\d.]+)/), px = num(/> 32: ([\d.]+)%/), forma = num(/1\/16\): ([\d.]+)/);
  worst = Math.max(worst, px);
  console.log(`${name.padEnd(24)} média ${med.toFixed(2).padStart(5)}  pixels>32 ${px.toFixed(2).padStart(6)}%  forma ${forma.toFixed(2)}`);
}
const only = process.argv[2]; // "temas" ou "transicoes" para rodar só uma parte
if (only !== 'transicoes') for (const theme of ['xerox', 'simas', 'analog', 'psy']) for (const c of cases) run(`${theme}-${c.id}`, theme, c);
if (only !== 'temas' && only !== 'flx4') for (const c of trCases) run(c.id, c.theme, c);
if (!only || only === 'flx4') for (const c of JSON.parse(fs.readFileSync('tools/ms-cases.json', 'utf8'))) run(c.id, c.theme, c);
console.log(`pior caso: ${worst.toFixed(2)}% de pixels diferentes`);
