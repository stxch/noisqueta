//! Mídias do Pulso (objeto `M` do web): imagens, GIFs/animações, vídeos e webcam.
//!
//! - Imagens e GIFs são decodificados uma vez (crate `image`) e ficam na memória.
//! - Vídeo e webcam vêm de um ffmpeg em subprocesso, quadro a quadro, por pipe.
//!   O vídeo só decodifica enquanto está selecionado; o ritmo é do app (acelera
//!   com o grave, como `playbackRate` no web).
//! - Carregar arquivos é lento e roda fora da thread principal (`load_*`).

pub mod ffmpeg;

use anyhow::{anyhow, Result};
use ffmpeg::{Input, Stream};
use image::AnimationDecoder;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub const THUMB_W: u32 = 192;
pub const THUMB_H: u32 = 120;
/// Orçamento de pixels de todos os quadros de uma animação (o web usava 1,2e8 em
/// ImageBitmap na GPU; aqui fica na RAM, então menos).
const GIF_BUDGET_PX: f64 = 4.0e7;
const GIF_MAX_FRAMES: usize = 300;
const VIDEO_MAX_W: u32 = 1920;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Image,
    Gif,
    Video,
    Cam,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Image => "imagem",
            Kind::Gif => "GIF",
            Kind::Video => "vídeo",
            Kind::Cam => "webcam",
        }
    }
}

pub struct GifFrame {
    pub rgba: Vec<u8>,
    pub dur_ms: f32,
}

enum Source {
    Image { w: u32, h: u32, rgba: Vec<u8> },
    Gif { w: u32, h: u32, frames: Vec<GifFrame> },
    Video { path: PathBuf, w: u32, h: u32, fps: f64, stream: Option<Stream> },
    Cam { name: String, stream: Option<Stream> },
}

pub struct Item {
    pub id: u64,
    pub name: String,
    pub kind: Kind,
    /// Miniatura RGBA `THUMB_W × THUMB_H` (cortada no formato, como no web).
    pub thumb: Vec<u8>,
    src: Source,
}

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

fn thumb_of(rgba: &[u8], w: u32, h: u32) -> Vec<u8> {
    match image::RgbaImage::from_raw(w, h, rgba.to_vec()) {
        Some(img) => image::DynamicImage::ImageRgba8(img).resize_to_fill(THUMB_W, THUMB_H, image::imageops::FilterType::Triangle).to_rgba8().into_raw(),
        None => vec![0; (THUMB_W * THUMB_H * 4) as usize],
    }
}

fn file_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn ext(p: &Path) -> String {
    p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

pub fn is_video(p: &Path) -> bool {
    matches!(ext(p).as_str(), "mp4" | "mov" | "mkv" | "webm" | "avi" | "m4v" | "wmv" | "mpg" | "mpeg")
}

pub fn is_image(p: &Path) -> bool {
    matches!(ext(p).as_str(), "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp")
}

/// Carrega um arquivo (imagem, GIF/WebP animado ou vídeo). Lento: chamar fora da thread principal.
pub fn load_file(path: &Path) -> Result<Item> {
    let name = file_name(path);
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    if is_video(path) {
        let (w0, h0, fps) = ffmpeg::probe(path)?;
        let (w, h) = ffmpeg::fit(w0, h0, VIDEO_MAX_W);
        let thumb = ffmpeg::grab_thumb(path, THUMB_W, THUMB_H).unwrap_or_else(|_| vec![0; (THUMB_W * THUMB_H * 4) as usize]);
        return Ok(Item { id, name, kind: Kind::Video, thumb, src: Source::Video { path: path.to_path_buf(), w, h, fps, stream: None } });
    }
    if !is_image(path) {
        return Err(anyhow!("formato não suportado: {name}"));
    }
    if matches!(ext(path).as_str(), "gif" | "webp") {
        if let Some(it) = load_anim(path, id, &name)? {
            return Ok(it);
        }
    }
    let img = image::open(path)?;
    let img = if img.width().max(img.height()) > 4096 { img.resize(4096, 4096, image::imageops::FilterType::Triangle) } else { img };
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let rgba = rgba.into_raw();
    Ok(Item { id, name, kind: Kind::Image, thumb: thumb_of(&rgba, w, h), src: Source::Image { w, h, rgba } })
}

/// GIF/WebP com mais de um quadro (decodeAnim do web). `None` = imagem parada.
fn load_anim(path: &Path, id: u64, name: &str) -> Result<Option<Item>> {
    let file = std::io::BufReader::new(std::fs::File::open(path)?);
    let frames = if ext(path) == "gif" {
        image::codecs::gif::GifDecoder::new(file)?.into_frames().take(GIF_MAX_FRAMES).collect::<Result<Vec<_>, _>>()?
    } else {
        let d = image::codecs::webp::WebPDecoder::new(file)?;
        if !d.has_animation() {
            return Ok(None);
        }
        d.into_frames().take(GIF_MAX_FRAMES).collect::<Result<Vec<_>, _>>()?
    };
    if frames.len() < 2 {
        return Ok(None);
    }
    let (w0, h0) = frames[0].buffer().dimensions();
    let n = frames.len() as f64;
    let k = (GIF_BUDGET_PX / n / (w0 as f64 * h0 as f64)).sqrt().min(1.0);
    let (w, h) = (((w0 as f64 * k).round() as u32).max(1), ((h0 as f64 * k).round() as u32).max(1));
    let mut out = Vec::with_capacity(frames.len());
    for f in frames {
        let (num, den) = f.delay().numer_denom_ms();
        let ms = if den == 0 { 100.0 } else { num as f32 / den as f32 };
        let buf = f.into_buffer();
        let buf = if (w, h) != (w0, h0) { image::imageops::resize(&buf, w, h, image::imageops::FilterType::Triangle) } else { buf };
        // como o web: no mínimo 20 ms por quadro (GIFs com atraso 0 rodariam soltos)
        out.push(GifFrame { rgba: buf.into_raw(), dur_ms: ms.max(20.0) });
    }
    let thumb = thumb_of(&out[0].rgba, w, h);
    Ok(Some(Item { id, name: name.to_string(), kind: Kind::Gif, thumb, src: Source::Gif { w, h, frames: out } }))
}

/// Webcam pelo DirectShow (via ffmpeg). Abre o stream já para pegar a miniatura.
pub fn load_camera(name: &str) -> Result<Item> {
    let mut stream = Stream::open(Input::Camera(name), 1280, 720, 30.0)?;
    // espera o primeiro quadro (até 4 s) para a miniatura e para saber que abriu
    let t0 = std::time::Instant::now();
    while !stream.latest() {
        if stream.ended || t0.elapsed().as_secs_f32() > 4.0 {
            return Err(anyhow!("a câmera {name} não mandou imagem (em uso por outro app?)"));
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let thumb = thumb_of(&stream.cur, 1280, 720);
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    Ok(Item { id, name: name.to_string(), kind: Kind::Cam, thumb, src: Source::Cam { name: name.to_string(), stream: Some(stream) } })
}

/// Quadro a enviar para a GPU.
pub struct FrameRef<'a> {
    pub w: u32,
    pub h: u32,
    pub rgba: &'a [u8],
}

/// A lista de mídias e a reprodução (objeto `M` + `tickMedia` + `select` do web).
#[derive(Default)]
pub struct MediaList {
    pub items: Vec<Item>,
    pub cur: Option<usize>,
    gif_t: f32,
    gif_i: usize,
    vid_t: f64,
    loaded: Option<u64>,
    /// Batidas desde a última troca (`S.sinceSwitch`).
    pub since_switch: u32,
    pub error: Option<String>,
}

impl MediaList {
    pub fn current(&self) -> Option<&Item> {
        self.cur.and_then(|i| self.items.get(i))
    }

    pub fn current_is_cam(&self) -> bool {
        self.current().is_some_and(|i| i.kind == Kind::Cam)
    }

    /// Adiciona; se é a primeira (ou uma webcam), já seleciona.
    pub fn push(&mut self, it: Item) {
        let is_cam = it.kind == Kind::Cam;
        if is_cam {
            // uma webcam só, como no web: a nova substitui a antiga
            if let Some(i) = self.items.iter().position(|x| x.kind == Kind::Cam) {
                self.items[i] = it;
                self.select(i as i64);
                return;
            }
        }
        self.items.push(it);
        if self.cur.is_none() || is_cam {
            self.select(self.items.len() as i64 - 1);
        }
    }

    /// `select(i)` do web (com volta: -1 = última).
    pub fn select(&mut self, i: i64) {
        if self.items.is_empty() {
            self.cur = None;
            return;
        }
        let n = self.items.len() as i64;
        let new = i.rem_euclid(n) as usize;
        // vídeo que sai de cena para de decodificar (a webcam continua aberta)
        if let Some(old) = self.cur {
            if old != new {
                if let Some(Item { src: Source::Video { stream, .. }, .. }) = self.items.get_mut(old) {
                    *stream = None;
                }
            }
        }
        self.cur = Some(new);
        self.loaded = None;
        self.gif_i = 0;
        self.gif_t = 0.0;
        self.vid_t = 0.0;
        self.since_switch = 0;
        self.error = None;
        // vídeo recomeça do início ao ser selecionado (currentTime = 0 no web)
        if let Some(Item { src: Source::Video { stream, .. }, .. }) = self.items.get_mut(new) {
            *stream = None;
        }
    }

    pub fn step(&mut self, d: i64) {
        if let Some(c) = self.cur {
            self.select(c as i64 + d);
        }
    }

    pub fn remove(&mut self, i: usize) {
        if i >= self.items.len() {
            return;
        }
        self.items.remove(i);
        match self.cur {
            Some(c) if c == i => {
                self.cur = None;
                if !self.items.is_empty() {
                    self.select(i.min(self.items.len() - 1) as i64);
                }
            }
            Some(c) if c > i => self.cur = Some(c - 1),
            _ => {}
        }
    }

    /// Parte de mídia do `onBeat`: troca automática a cada `every` batidas.
    pub fn on_beat(&mut self, every: u32) {
        self.since_switch += 1;
        if every > 0 && self.items.len() > 1 && self.since_switch >= every {
            self.step(1);
        }
    }

    /// Quadro mais recente da webcam da lista (para o picture-in-picture da
    /// gravação), mesmo que ela não seja a mídia selecionada.
    pub fn cam_frame(&mut self) -> Option<FrameRef<'_>> {
        let it = self.items.iter_mut().find(|x| x.kind == Kind::Cam)?;
        let Source::Cam { stream: Some(s), .. } = &mut it.src else { return None };
        s.latest();
        (s.frames > 0).then_some(FrameRef { w: s.w, h: s.h, rgba: &s.cur })
    }

    /// Faz a mídia atual subir de novo para a GPU (renderizador recriado).
    pub fn reload(&mut self) {
        self.loaded = None;
    }

    pub fn has_cam(&self) -> bool {
        self.items.iter().any(|x| x.kind == Kind::Cam)
    }

    /// `tickMedia`: avança GIF/vídeo no ritmo `rate` e devolve o quadro novo, se mudou.
    pub fn tick(&mut self, dt: f32, rate: f32) -> Option<FrameRef<'_>> {
        let i = self.cur?;
        let changed_item = self.loaded != Some(self.items[i].id);
        let id = self.items[i].id;
        let item = &mut self.items[i];
        match &mut item.src {
            Source::Image { w, h, rgba } => {
                if changed_item {
                    self.loaded = Some(id);
                    return Some(FrameRef { w: *w, h: *h, rgba });
                }
                None
            }
            Source::Gif { w, h, frames } => {
                let mut changed = changed_item;
                self.gif_t += dt * 1000.0 * rate;
                let mut guard = 0;
                while self.gif_t >= frames[self.gif_i].dur_ms && guard < 50 {
                    self.gif_t -= frames[self.gif_i].dur_ms;
                    self.gif_i = (self.gif_i + 1) % frames.len();
                    changed = true;
                    guard += 1;
                }
                if changed {
                    self.loaded = Some(id);
                    return Some(FrameRef { w: *w, h: *h, rgba: &frames[self.gif_i].rgba });
                }
                None
            }
            Source::Video { path, w, h, fps, stream } => {
                if stream.is_none() {
                    match Stream::open(Input::File(path), *w, *h, *fps) {
                        Ok(s) => *stream = Some(s),
                        Err(e) => {
                            self.error = Some(format!("{}: {e}", item.name));
                            self.loaded = Some(id);
                            return None;
                        }
                    }
                }
                let s = stream.as_mut()?;
                // o tempo do vídeo anda no ritmo do grave; pega quantos quadros couberem
                self.vid_t += (dt * rate) as f64;
                let step = 1.0 / s.fps;
                let mut changed = false;
                let mut guard = 0;
                while self.vid_t >= step && guard < 8 {
                    self.vid_t -= step;
                    if s.next() {
                        changed = true;
                    }
                    guard += 1;
                }
                self.vid_t = self.vid_t.min(step * 4.0);
                if changed || (changed_item && s.frames > 0) {
                    self.loaded = Some(id);
                    return Some(FrameRef { w: s.w, h: s.h, rgba: &s.cur });
                }
                None
            }
            Source::Cam { name, stream } => {
                if stream.as_ref().is_none_or(|s| s.ended) {
                    // câmera caiu ou foi fechada: tenta reabrir
                    match Stream::open(Input::Camera(name), 1280, 720, 30.0) {
                        Ok(s) => *stream = Some(s),
                        Err(e) => {
                            self.error = Some(format!("{name}: {e}"));
                            return None;
                        }
                    }
                }
                let s = stream.as_mut()?;
                if s.latest() || (changed_item && s.frames > 0) {
                    self.loaded = Some(id);
                    return Some(FrameRef { w: s.w, h: s.h, rgba: &s.cur });
                }
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(kind: Kind) -> Item {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let src = match kind {
            Kind::Gif => Source::Gif { w: 1, h: 1, frames: vec![GifFrame { rgba: vec![255, 0, 0, 255], dur_ms: 100.0 }, GifFrame { rgba: vec![0, 255, 0, 255], dur_ms: 100.0 }] },
            _ => Source::Image { w: 1, h: 1, rgba: vec![9, 9, 9, 255] },
        };
        Item { id, name: "x".into(), kind, thumb: vec![], src }
    }

    #[test]
    fn lista_troca_e_volta() {
        let mut m = MediaList::default();
        m.push(item(Kind::Image));
        m.push(item(Kind::Image));
        m.push(item(Kind::Image));
        assert_eq!(m.cur, Some(0));
        m.step(-1);
        assert_eq!(m.cur, Some(2));
        m.step(1);
        assert_eq!(m.cur, Some(0));
        m.remove(0);
        assert_eq!(m.cur, Some(0));
        assert_eq!(m.items.len(), 2);
    }

    #[test]
    fn troca_automatica_por_batidas() {
        let mut m = MediaList::default();
        m.push(item(Kind::Image));
        m.push(item(Kind::Image));
        for _ in 0..7 {
            m.on_beat(8);
        }
        assert_eq!(m.cur, Some(0));
        m.on_beat(8);
        assert_eq!(m.cur, Some(1));
    }

    #[test]
    fn gif_anda_no_ritmo_e_acelera() {
        let mut m = MediaList::default();
        m.push(item(Kind::Gif));
        assert!(m.tick(0.0, 1.0).is_some(), "primeiro quadro sobe na seleção");
        assert!(m.tick(0.05, 1.0).is_none(), "50 ms ainda no quadro 0");
        let f = m.tick(0.06, 1.0).expect("110 ms: quadro 1");
        assert_eq!(f.rgba[1], 255);
        // com rate 2 (grave forte) 50 ms já vira o quadro
        assert!(m.tick(0.05, 2.0).is_some());
    }

    #[test]
    fn imagem_sobe_uma_vez() {
        let mut m = MediaList::default();
        m.push(item(Kind::Image));
        assert!(m.tick(0.016, 1.0).is_some());
        assert!(m.tick(0.016, 1.0).is_none());
    }

    #[test]
    fn fit_mantem_proporcao_e_pares() {
        assert_eq!(ffmpeg::fit(3840, 2160, 1920), (1920, 1080));
        assert_eq!(ffmpeg::fit(1279, 721, 1920), (1278, 720));
    }
}
