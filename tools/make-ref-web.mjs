// Gera tools/ref-web.html: cópia do index.html com um gancho para congelar
// tempo e sinais e salvar o quadro em PNG. O index.html original não muda.
// Uso: node tools/make-ref-web.mjs
//
// No navegador (servido por tools/serve.mjs), no console:
//   await __pulsoSnap({theme:'xerox', image:'/refs/ref-01-e72df635-image.jpg', size:[1280,720],
//                      t:12.5, b:.3, m:.4, h:.3, beat:0, sn:0, sc:0, bc:0, hue:0, rot:0,
//                      frames:30, save:'xerox-ref01-web.png'})
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
let s = fs.readFileSync(path.join(root, 'index.html'), 'utf8');

function rep(a, b) {
  if (!s.includes(a)) throw new Error('trecho não encontrado no index.html: ' + a.slice(0, 60));
  s = s.replace(a, b);
}

// 1) tamanho do canvas forçado pelo gancho
rep('const w = Math.max(2, Math.round(innerWidth * d)), h = Math.max(2, Math.round(innerHeight * d));',
    'const w = window.__size ? window.__size[0] : Math.max(2, Math.round(innerWidth * d)), h = window.__size ? window.__size[1] : Math.max(2, Math.round(innerHeight * d));');
// 2) WebGL com preserveDrawingBuffer para ler o canvas
rep("cv.getContext('webgl', {antialias:false, alpha:false, premultipliedAlpha:false})",
    "cv.getContext('webgl', {antialias:false, alpha:false, premultipliedAlpha:false, preserveDrawingBuffer:true})");
// 3) gancho + quadro congelado
rep('let last = performance.now();\nfunction frame(now) {', `/* ===== gancho de comparação com o Pulso nativo (só nesta cópia) ===== */
let SNAP = null;
const MS0 = JSON.stringify(Object.assign({}, MS, {int: 1}));
window.__pulsoSnap = async (z) => {
  P.theme = z.theme || 'xerox'; Object.assign(P, T[P.theme].d);
  if (z.image) { const im = new Image(); im.src = z.image; await im.decode();
    M.items = [{kind:'image', el:im, name:z.image, thumb:''}]; M.cur = 0; M.loaded = null; }
  else { M.items = []; M.cur = -1; M.has = 0; }
  if (z.size) window.__size = z.size;
  resize(true); cur = 0;
  // transição congelada: tema antigo z.from, modo z.mode, progresso linear z.p
  TR.pending = null; XF.active = false;
  if (z.from) { TR.active = true; TR.from = z.from; TR.prm = Object.assign({}, T[z.from].d); TR.mode = z.mode; TR.p = z.p; TR.dur = 1e9; }
  else TR.active = false;
  SNAP = z;
  // estado da FLX4 (MS) congelado: volta ao padrão e aplica z.ms
  Object.assign(MS, JSON.parse(MS0)); MS.fx = Object.assign({}, JSON.parse(MS0).fx);
  if (z.ms) { const m = Object.assign({}, z.ms);
    if ('fxType' in m) { MS.fx.type = m.fxType; delete m.fxType; }
    if ('fxA' in m) { MS.fx.a = m.fxA; delete m.fxA; }
    Object.assign(MS, m); }
  const apply = () => Object.assign(S, {bass:z.b||0, mid:z.m||0, high:z.h||0, beat:z.beat||0, sn:z.sn||0,
    snCount:z.sc||0, beatCount:z.bc||0, hue:z.hue||0, rot:z.rot||0});
  for (let i = 0; i < (z.frames || 30); i++) { apply(); tickMedia(0); render(z.t || 0, 0); }
  const url = cv.toDataURL('image/png');
  if (z.save) await fetch('/save/' + z.save, {method:'POST', body:url});
  return [cv.width, cv.height];
};
// roda todos os casos de tools/cases.json para os 4 temas
window.__pulsoCases = async () => {
  const cases = await (await fetch('/tools/cases.json')).json();
  const done = [];
  for (const theme of ORDER) for (const c of cases) {
    await __pulsoSnap(Object.assign({}, c, {theme, image: c.image ? '/' + c.image : null, size:[1280,720], frames:30, save: theme + '-' + c.id + '-web.png'}));
    done.push(theme + '-' + c.id);
  }
  const trc = (await (await fetch('/tools/tr-cases.json')).json()).concat(await (await fetch('/tools/ms-cases.json')).json());
  for (const c of trc) {
    await __pulsoSnap(Object.assign({}, c, {image: c.image ? '/' + c.image : null, size:[1280,720], frames:30, save: c.id + '-web.png'}));
    done.push(c.id);
  }
  return done;
};
let last = performance.now();
function frame(now) {
  if (SNAP) { requestAnimationFrame(frame); return; }`);
// 4) MIDI não conecta sozinho nesta cópia
rep('connectMidi();\n\n/* ================= medidores', '/* connectMidi(); */\n\n/* ================= medidores');

fs.writeFileSync(path.join(root, 'tools', 'ref-web.html'), s.replace('<title>Pulso · visuais reativos</title>', '<title>Pulso · referência web (gancho de snapshot)</title>'));
console.log('gerado tools/ref-web.html');
