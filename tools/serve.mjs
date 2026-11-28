// Servidor estático mínimo para comparar o web com o nativo.
// Uso: node tools/serve.mjs   ->  http://127.0.0.1:8765/tools/ref-web.html
// Serve a pasta do projeto e aceita POST /save/<nome>.png (data URL no corpo),
// gravando em snapshots/. Só escuta em 127.0.0.1.
import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const types = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript', '.mjs': 'text/javascript', '.png': 'image/png', '.jpg': 'image/jpeg', '.jpeg': 'image/jpeg', '.gif': 'image/gif', '.json': 'application/json' };

http.createServer((req, res) => {
  const url = decodeURIComponent(new URL(req.url, 'http://x').pathname);
  if (req.method === 'POST' && url.startsWith('/save/')) {
    const name = path.basename(url).replace(/[^\w.-]/g, '_');
    if (!name.endsWith('.png')) { res.writeHead(400).end('só .png'); return; }
    let body = '';
    req.on('data', c => { body += c; if (body.length > 50e6) req.destroy(); });
    req.on('end', () => {
      const b64 = body.replace(/^data:image\/png;base64,/, '');
      fs.mkdirSync(path.join(root, 'snapshots'), { recursive: true });
      fs.writeFileSync(path.join(root, 'snapshots', name), Buffer.from(b64, 'base64'));
      res.writeHead(200).end('ok');
      console.log('salvo snapshots/' + name);
    });
    return;
  }
  const file = path.join(root, url === '/' ? '/tools/ref-web.html' : url);
  if (!file.startsWith(root)) { res.writeHead(403).end(); return; }
  fs.readFile(file, (err, data) => {
    if (err) { res.writeHead(404).end('não encontrado'); return; }
    res.writeHead(200, { 'Content-Type': types[path.extname(file).toLowerCase()] || 'application/octet-stream' }).end(data);
  });
}).listen(8765, '127.0.0.1', () => console.log('http://127.0.0.1:8765/tools/ref-web.html'));
