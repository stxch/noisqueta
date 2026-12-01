//! Câmeras do set: webcams do notebook e celulares pela rede local.
//!
//! - `Rig` junta as câmeras ao vivo, cada uma com um papel
//!   (`pulso_core::director::Role`), e entrega o quadro mais recente de cada.
//! - `PhoneServer` serve a página da câmera (HTTPS com certificado próprio,
//!   porque o navegador só libera a câmera em página segura) e recebe os
//!   quadros em JPEG que cada celular manda; gravações feitas no celular
//!   chegam inteiras no fim (`/upload`).

use anyhow::{anyhow, Context, Result};
use pulso_core::director::{CamInfo, Role};
use pulso_media::ffmpeg::Stream;
use std::collections::HashMap;
use std::io::Read;
use std::net::UdpSocket;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const PAGE: &str = include_str!("cam.html");
pub const PORT: u16 = 47800;

/// Último quadro de um celular.
#[derive(Default)]
pub struct PhoneFrame {
    pub name: String,
    pub role: Role,
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
    pub seq: u64,
    pub last: Option<Instant>,
}

type Phones = Arc<Mutex<HashMap<String, PhoneFrame>>>;

pub struct PhoneServer {
    /// Endereço para abrir no celular, com a senha (https://<ip>:47800/?k=…).
    /// Sem a senha o servidor recusa quadros, gravações e o preview.
    pub url: String,
    phones: Phones,
    /// Gravações recebidas dos celulares (caminhos), para o painel mostrar.
    pub uploads: Arc<Mutex<Vec<PathBuf>>>,
    /// Preview do visual para o celular (página /ver).
    pub preview: Preview,
    _server: Arc<tiny_http::Server>,
}

/// Último quadro do visual (RGBA pequeno) e quando alguém pediu pela última vez.
#[derive(Default)]
pub struct PreviewState {
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
    pub seq: u64,
    pub asked: Option<Instant>,
    jpeg: (u64, Vec<u8>),
}
pub type Preview = Arc<Mutex<PreviewState>>;

const VIEW: &str = r#"<!doctype html><html lang="pt-BR"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>NOISQUETA · preview</title>
<style>html,body{margin:0;background:#000;color:#bbb;font:14px system-ui;height:100%}img{width:100%;height:100%;object-fit:contain;display:block}#s{position:fixed;left:8px;top:6px;opacity:.6}</style></head>
<body><img id="v" alt=""><div id="s">NOISQUETA · preview</div><script>
const v=document.getElementById('v'),s=document.getElementById('s');let url=null;const K=new URLSearchParams(location.search).get('k')||'';
async function loop(){for(;;){try{const r=await fetch('/ver.jpg?k='+K+'&t='+Date.now(),{cache:'no-store'});if(r.status===403){s.textContent='sem a senha: abra pelo link do NOISQUETA';await new Promise(f=>setTimeout(f,3000));}else if(r.status===200){const b=await r.blob();const u=URL.createObjectURL(b);v.src=u;if(url)URL.revokeObjectURL(url);url=u;s.textContent='';}else{s.textContent='esperando o visual…';await new Promise(f=>setTimeout(f,500));}}catch(e){s.textContent='sem conexão…';await new Promise(f=>setTimeout(f,1000));}await new Promise(f=>setTimeout(f,80));}}
loop();document.body.onclick=()=>document.documentElement.requestFullscreen&&document.documentElement.requestFullscreen();
</script></body></html>"#;

/// Senha da câmera do celular: fica guardada (o celular que já leu o QR
/// continua entrando) e só quem leu o QR a tem.
fn token(dir: &Path) -> String {
    let p = dir.join("camera-token.txt");
    if let Ok(t) = std::fs::read_to_string(&p) {
        let t = t.trim().to_string();
        if t.len() >= 16 && t.chars().all(|c| c.is_ascii_hexdigit()) {
            return t;
        }
    }
    use std::hash::{BuildHasher, Hasher};
    let mut out = String::new();
    for i in 0..2u64 {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u64(i);
        h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
        out.push_str(&format!("{:016x}", h.finish()));
    }
    let _ = std::fs::create_dir_all(dir);
    let _ = std::fs::write(&p, &out);
    out
}

/// IP desta máquina na rede local (o da rota padrão).
pub fn lan_ip() -> Option<String> {
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.168.0.1:9").or_else(|_| s.connect("10.0.0.1:9")).ok()?;
    let ip = s.local_addr().ok()?.ip();
    (!ip.is_loopback() && !ip.is_unspecified()).then(|| ip.to_string())
}

/// Certificado próprio guardado em `dir` (o celular aceita o aviso uma vez e
/// continua valendo nas próximas aberturas). Refeito se o IP mudar.
fn cert(dir: &Path, ip: &str) -> Result<(Vec<u8>, Vec<u8>)> {
    let (cp, kp, ipf) = (dir.join("camera-cert.pem"), dir.join("camera-key.pem"), dir.join("camera-ip.txt"));
    if let (Ok(c), Ok(k), Ok(i)) = (std::fs::read(&cp), std::fs::read(&kp), std::fs::read_to_string(&ipf)) {
        if i.trim() == ip {
            return Ok((c, k));
        }
    }
    let names = vec![ip.to_string(), "localhost".to_string(), "noisqueta.local".to_string()];
    let ck = rcgen::generate_simple_self_signed(names).context("gerar certificado")?;
    let (c, k) = (ck.cert.pem().into_bytes(), ck.key_pair.serialize_pem().into_bytes());
    let _ = std::fs::create_dir_all(dir);
    let _ = std::fs::write(&cp, &c);
    let _ = std::fs::write(&kp, &k);
    let _ = std::fs::write(&ipf, ip);
    Ok((c, k))
}

fn query(url: &str) -> HashMap<String, String> {
    let q = url.split_once('?').map(|x| x.1).unwrap_or("");
    q.split('&')
        .filter_map(|kv| kv.split_once('='))
        .map(|(k, v)| (k.to_string(), decode(v)))
        .collect()
}

fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len() => {
                if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                    out.push(v);
                    i += 2;
                }
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn role_of(s: &str) -> Role {
    match s {
        "ddj" => Role::Ddj,
        "publico" => Role::Publico,
        "secundaria" => Role::Secundaria,
        _ => Role::Principal,
    }
}

fn safe_name(s: &str) -> String {
    s.chars().map(|c| if c.is_alphanumeric() || c == '-' { c } else { '_' }).take(24).collect()
}

impl PhoneServer {
    /// Liga o servidor em `0.0.0.0:47800`. `cert_dir`: onde guardar o
    /// certificado; `upload_dir`: onde salvar gravações vindas dos celulares.
    pub fn start(cert_dir: &Path, upload_dir: PathBuf) -> Result<Self> {
        let ip = lan_ip().ok_or_else(|| anyhow!("sem rede local (conecte o notebook no Wi-Fi)"))?;
        let (certificate, private_key) = cert(cert_dir, &ip)?;
        let token = Arc::new(token(cert_dir));
        let server = tiny_http::Server::https(("0.0.0.0", PORT), tiny_http::SslConfig { certificate, private_key })
            .map_err(|e| anyhow!("abrir a porta {PORT}: {e}"))?;
        let server = Arc::new(server);
        let phones: Phones = Arc::default();
        let uploads: Arc<Mutex<Vec<PathBuf>>> = Arc::default();
        let preview: Preview = Arc::default();
        for k in 0..4 {
            let (s, p, u, dir, pv, tk) = (server.clone(), phones.clone(), uploads.clone(), upload_dir.clone(), preview.clone(), token.clone());
            std::thread::Builder::new().name(format!("noisqueta-cam-{k}")).spawn(move || serve(s, p, u, dir, pv, tk))?;
        }
        log::info!("câmera do celular: https://{ip}:{PORT}/");
        Ok(Self { url: format!("https://{ip}:{PORT}/?k={token}"), phones, uploads, preview, _server: server })
    }

    /// Celulares que mandaram imagem nos últimos `secs` segundos.
    pub fn live(&self, secs: f32) -> Vec<(String, String, Role)> {
        let Ok(g) = self.phones.lock() else { return vec![] };
        g.iter()
            .filter(|(_, f)| f.last.is_some_and(|t| t.elapsed().as_secs_f32() < secs))
            .map(|(id, f)| (id.clone(), f.name.clone(), f.role))
            .collect()
    }

    /// Copia o quadro do celular `id` se for novo (`seq` diferente).
    fn copy_if_new(&self, id: &str, seq: &mut u64, w: &mut u32, h: &mut u32, buf: &mut Vec<u8>) -> bool {
        let Ok(g) = self.phones.lock() else { return false };
        let Some(f) = g.get(id) else { return false };
        if f.seq == *seq || f.rgba.is_empty() {
            return false;
        }
        *seq = f.seq;
        *w = f.w;
        *h = f.h;
        buf.clear();
        buf.extend_from_slice(&f.rgba);
        true
    }

    /// Alguém está com a página /ver aberta (pediu quadro nos últimos 2 s).
    pub fn preview_wanted(&self) -> bool {
        self.preview.lock().ok().and_then(|p| p.asked).is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(2))
    }

    /// Entrega um quadro novo do visual (RGBA, w × h).
    pub fn set_preview(&self, w: u32, h: u32, rgba: &[u8]) {
        if let Ok(mut p) = self.preview.lock() {
            p.w = w;
            p.h = h;
            p.rgba.clear();
            p.rgba.extend_from_slice(rgba);
            p.seq += 1;
        }
    }

    /// Endereço da página de preview.
    pub fn preview_url(&self) -> String {
        format!("{}ver", self.url)
    }

    fn last_seen(&self, id: &str) -> Option<Instant> {
        self.phones.lock().ok()?.get(id)?.last
    }
}

fn serve(s: Arc<tiny_http::Server>, phones: Phones, uploads: Arc<Mutex<Vec<PathBuf>>>, dir: PathBuf, preview: Preview, token: Arc<String>) {
    let html = tiny_http::Header::from_bytes(&b"Content-Type"[..], &b"text/html; charset=utf-8"[..]).unwrap();
    loop {
        let Ok(mut rq) = s.recv() else { return };
        let url = rq.url().to_string();
        let path = url.split('?').next().unwrap_or("/");
        // quadros, gravações e o preview só com a senha do QR
        let needs_key = matches!(path, "/frame" | "/upload" | "/ver.jpg");
        if needs_key && query(&url).get("k").map(String::as_str) != Some(token.as_str()) {
            let _ = rq.respond(tiny_http::Response::empty(403));
            continue;
        }
        let resp = match (rq.method(), path) {
            (tiny_http::Method::Get, "/") | (tiny_http::Method::Get, "/index.html") => {
                let _ = rq.respond(tiny_http::Response::from_string(PAGE).with_header(html.clone()));
                continue;
            }
            (tiny_http::Method::Post, "/frame") => {
                let q = query(&url);
                let id = q.get("id").cloned().unwrap_or_default();
                let mut body = Vec::with_capacity(rq.body_length().unwrap_or(0).min(4 << 20));
                if id.is_empty() || rq.as_reader().take(8 << 20).read_to_end(&mut body).is_err() {
                    400
                } else {
                    match image::load_from_memory_with_format(&body, image::ImageFormat::Jpeg) {
                        Ok(img) => {
                            let img = img.to_rgba8();
                            if let Ok(mut g) = phones.lock() {
                                let f = g.entry(id).or_default();
                                f.name = q.get("name").cloned().unwrap_or_else(|| "celular".into());
                                f.role = role_of(q.get("role").map(String::as_str).unwrap_or(""));
                                f.w = img.width();
                                f.h = img.height();
                                f.rgba = img.into_raw();
                                f.seq += 1;
                                f.last = Some(Instant::now());
                            }
                            204
                        }
                        Err(_) => 415,
                    }
                }
            }
            (tiny_http::Method::Post, "/upload") => {
                let q = query(&url);
                let ext = match q.get("ext").map(String::as_str) {
                    Some("mp4") => "mp4",
                    _ => "webm",
                };
                let name = safe_name(q.get("name").map(String::as_str).unwrap_or("celular"));
                let _ = std::fs::create_dir_all(&dir);
                let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                let p = dir.join(format!("celular-{name}-{stamp}.{ext}"));
                match std::fs::File::create(&p).and_then(|mut f| std::io::copy(&mut rq.as_reader().take(8 << 30), &mut f)) {
                    Ok(n) => {
                        log::info!("gravação do celular salva: {} ({:.0} MB)", p.display(), n as f64 / 1e6);
                        if let Ok(mut u) = uploads.lock() {
                            u.push(p);
                        }
                        200
                    }
                    Err(e) => {
                        log::warn!("gravação do celular: {e}");
                        500
                    }
                }
            }
            (tiny_http::Method::Get, "/ver") => {
                let _ = rq.respond(tiny_http::Response::from_string(VIEW).with_header(html.clone()));
                continue;
            }
            (tiny_http::Method::Get, "/ver.jpg") => {
                // JPEG feito na hora, uma vez por quadro novo (vários celulares dividem)
                let jpg = preview.lock().ok().and_then(|mut p| {
                    p.asked = Some(Instant::now());
                    if p.rgba.is_empty() {
                        return None;
                    }
                    if p.jpeg.0 != p.seq {
                        let mut out = Vec::with_capacity(64 << 10);
                        let rgb: Vec<u8> = p.rgba.chunks_exact(4).flat_map(|c| [c[0], c[1], c[2]]).collect();
                        let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 70);
                        if enc.encode(&rgb, p.w, p.h, image::ExtendedColorType::Rgb8).is_err() {
                            return None;
                        }
                        p.jpeg = (p.seq, out);
                    }
                    Some(p.jpeg.1.clone())
                });
                match jpg {
                    Some(b) => {
                        let ct = tiny_http::Header::from_bytes(&b"Content-Type"[..], &b"image/jpeg"[..]).unwrap();
                        let nc = tiny_http::Header::from_bytes(&b"Cache-Control"[..], &b"no-store"[..]).unwrap();
                        let _ = rq.respond(tiny_http::Response::from_data(b).with_header(ct).with_header(nc));
                        continue;
                    }
                    None => 204,
                }
            }
            (tiny_http::Method::Get, "/ping") => 204,
            _ => 404,
        };
        let _ = rq.respond(tiny_http::Response::empty(resp));
    }
}

/// QR code do endereço, como imagem RGBA (preto no branco, borda de 4 módulos).
pub fn qr_rgba(text: &str, scale: u32) -> Option<(u32, u32, Vec<u8>)> {
    let code = qrcode::QrCode::new(text.as_bytes()).ok()?;
    let n = code.width() as u32;
    let size = (n + 8) * scale;
    let mut out = vec![255u8; (size * size * 4) as usize];
    for y in 0..n {
        for x in 0..n {
            if code[(x as usize, y as usize)] == qrcode::Color::Dark {
                for dy in 0..scale {
                    for dx in 0..scale {
                        let (px, py) = ((x + 4) * scale + dx, (y + 4) * scale + dy);
                        let i = ((py * size + px) * 4) as usize;
                        out[i..i + 3].copy_from_slice(&[8, 8, 10]);
                    }
                }
            }
        }
    }
    Some((size, size, out))
}

enum Feed {
    Webcam(Stream),
    Phone(String),
}

pub struct Cam {
    pub label: String,
    pub role: Role,
    /// Nome do DirectShow (webcam) ou id do celular.
    pub key: String,
    pub is_phone: bool,
    feed: Feed,
    pub w: u32,
    pub h: u32,
    pub buf: Vec<u8>,
    /// `buf` está em NV12 (webcam) em vez de RGBA (celular).
    pub nv12: bool,
    seq: u64,
    pub frames: u64,
    last_new: Option<Instant>,
}

impl Cam {
    pub fn alive(&self) -> bool {
        self.last_new.is_some_and(|t| t.elapsed() < Duration::from_secs(3))
    }
}

#[derive(Default)]
pub struct Rig {
    pub cams: Vec<Cam>,
    pub phones: Option<PhoneServer>,
    /// Câmera cujo quadro mudou desde a última leitura (para subir para a GPU).
    dirty: Vec<bool>,
    /// Altura e fps pedidos às webcams (perfil de desempenho). 0 = 720p30.
    pub cam_h: u32,
    pub cam_fps: u32,
    pip_rgba: Vec<u8>,
}

impl Rig {
    pub fn add_webcam(&mut self, name: &str, role: Role) -> Result<()> {
        if self.cams.iter().any(|c| !c.is_phone && c.key == name) {
            return Ok(());
        }
        let h = if self.cam_h == 0 { 720 } else { self.cam_h.clamp(240, 1080) };
        let fps = if self.cam_fps == 0 { 30 } else { self.cam_fps };
        let s = Stream::open_camera_nv12(name, h * 16 / 9, h, fps as f64)?;
        self.cams.push(Cam {
            label: name.to_string(),
            role,
            key: name.to_string(),
            is_phone: false,
            w: s.w,
            h: s.h,
            buf: Vec::new(),
            nv12: s.nv12,
            feed: Feed::Webcam(s),
            seq: 0,
            frames: 0,
            last_new: Some(Instant::now()),
        });
        self.dirty.push(false);
        Ok(())
    }

    pub fn remove(&mut self, i: usize) {
        if i < self.cams.len() {
            self.cams.remove(i);
            self.dirty.remove(i);
        }
    }

    /// Lê os quadros novos e adiciona celulares que acabaram de se conectar.
    /// Barato: copia só quando chegou quadro novo.
    pub fn poll(&mut self) {
        if let Some(ps) = &self.phones {
            for (id, name, role) in ps.live(3.0) {
                if !self.cams.iter().any(|c| c.is_phone && c.key == id) {
                    log::info!("celular conectado: {name} ({})", role.label());
                    self.cams.push(Cam {
                        label: name,
                        role,
                        key: id.clone(),
                        is_phone: true,
                        feed: Feed::Phone(id),
                        w: 0,
                        h: 0,
                        buf: Vec::new(),
                        nv12: false,
                        seq: 0,
                        frames: 0,
                        last_new: None,
                    });
                    self.dirty.push(false);
                }
            }
        }
        for (i, c) in self.cams.iter_mut().enumerate() {
            let got = match &mut c.feed {
                Feed::Webcam(s) => {
                    let g = s.latest();
                    if g {
                        c.w = s.w;
                        c.h = s.h;
                        c.nv12 = s.nv12;
                        // troca os buffers em vez de copiar 1–3 MB por quadro
                        std::mem::swap(&mut c.buf, &mut s.cur);
                        if s.cur.len() != c.buf.len() {
                            s.cur = vec![0u8; c.buf.len()];
                        }
                    }
                    g
                }
                Feed::Phone(id) => match &self.phones {
                    Some(ps) => {
                        let g = ps.copy_if_new(id, &mut c.seq, &mut c.w, &mut c.h, &mut c.buf);
                        if let Some(t) = ps.last_seen(id) {
                            if g {
                                c.last_new = Some(t);
                            }
                        }
                        g
                    }
                    None => false,
                },
            };
            if got {
                c.frames += 1;
                c.last_new = Some(Instant::now());
                self.dirty[i] = true;
            }
        }
    }

    pub fn info(&self) -> Vec<CamInfo> {
        self.cams.iter().map(|c| CamInfo { role: c.role, alive: c.alive() }).collect()
    }

    /// Quadro da câmera `i` se mudou desde a última chamada (ou `force`).
    /// Quadro novo da câmera `i`: (largura, altura, bytes, é NV12).
    pub fn take_frame(&mut self, i: usize, force: bool) -> Option<(u32, u32, &[u8], bool)> {
        let c = self.cams.get(i)?;
        let d = self.dirty.get_mut(i)?;
        if (!*d && !force) || c.buf.is_empty() || c.w == 0 {
            return None;
        }
        *d = false;
        Some((c.w, c.h, &c.buf, c.nv12))
    }

    /// Quadro atual de uma câmera em RGBA (picture-in-picture), sem mexer no
    /// "mudou". Webcam em NV12 vira RGBA pela metade da resolução (barato:
    /// o PiP ocupa 1/4 da largura do vídeo).
    pub fn frame_rgba(&mut self, i: usize) -> Option<(u32, u32, &[u8])> {
        let c = self.cams.get_mut(i)?;
        if c.buf.is_empty() || c.w == 0 {
            return None;
        }
        if !c.nv12 {
            return Some((c.w, c.h, &c.buf[..]));
        }
        let (w, h) = (c.w as usize, c.h as usize);
        let (ow, oh) = (w / 2, h / 2);
        let out = &mut self.pip_rgba;
        out.resize(ow * oh * 4, 255);
        for y in 0..oh {
            for x in 0..ow {
                let yy = c.buf[(y * 2) * w + x * 2] as f32;
                let ci = w * h + y * w + x * 2;
                let (cb, cr) = (c.buf[ci] as f32 - 128.0, c.buf[ci + 1] as f32 - 128.0);
                let l = (yy - 16.0) * 1.164;
                let o = (y * ow + x) * 4;
                out[o] = (l + 1.596 * cr).clamp(0.0, 255.0) as u8;
                out[o + 1] = (l - 0.392 * cb - 0.813 * cr).clamp(0.0, 255.0) as u8;
                out[o + 2] = (l + 2.017 * cb).clamp(0.0, 255.0) as u8;
            }
        }
        Some((ow as u32, oh as u32, &self.pip_rgba[..]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_e_nomes() {
        let q = query("/frame?id=ab12&role=ddj&name=cel%20do%20lu+cas");
        assert_eq!(q["id"], "ab12");
        assert_eq!(role_of(&q["role"]), Role::Ddj);
        assert_eq!(q["name"], "cel do lu cas");
        assert_eq!(safe_name("a/b\\c:d"), "a_b_c_d");
    }

    #[test]
    fn qr_tem_tamanho_certo() {
        let (w, h, px) = qr_rgba("https://192.168.0.10:47800/", 4).unwrap();
        assert_eq!(w, h);
        assert_eq!(px.len(), (w * h * 4) as usize);
        assert!(px.chunks(4).any(|p| p[0] < 50), "tem módulos escuros");
    }
}
