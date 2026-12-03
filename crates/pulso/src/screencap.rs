//! Captura de uma região da tela (Deck Visualizer, modo experimental):
//! espelha, por exemplo, as waveforms dos decks na janela do Rekordbox.
//!
//! Só leitura do que já está na tela (BitBlt da área de trabalho): não toca
//! no Rekordbox, não lê memória nem arquivos dele. Só funciona com a região
//! visível (janela minimizada ou coberta mostra o que estiver por cima) e
//! captura o que houver ali — inclusive nomes de faixa. Roda numa thread a
//! ~30 q/s e só existe enquanto alguma superfície usa a fonte "tela".

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Shot {
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
    pub seq: u64,
    pub err: Option<String>,
}

pub struct ScreenCap {
    pub region: [i32; 4],
    pub shot: Arc<Mutex<Shot>>,
    stop: Arc<AtomicBool>,
}

impl Drop for ScreenCap {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

#[cfg(windows)]
mod win {
    #[repr(C)]
    pub struct BitmapInfoHeader {
        pub size: u32,
        pub width: i32,
        pub height: i32,
        pub planes: u16,
        pub bit_count: u16,
        pub compression: u32,
        pub size_image: u32,
        pub xppm: i32,
        pub yppm: i32,
        pub clr_used: u32,
        pub clr_important: u32,
    }
    #[repr(C)]
    pub struct BitmapInfo {
        pub header: BitmapInfoHeader,
        pub colors: [u32; 1],
    }
    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    pub struct Rect {
        pub left: i32,
        pub top: i32,
        pub right: i32,
        pub bottom: i32,
    }
    pub type Hwnd = isize;
    #[link(name = "user32")]
    extern "system" {
        pub fn GetDC(hwnd: Hwnd) -> isize;
        pub fn ReleaseDC(hwnd: Hwnd, dc: isize) -> i32;
        pub fn EnumWindows(cb: extern "system" fn(Hwnd, isize) -> i32, lp: isize) -> i32;
        pub fn GetWindowTextW(hwnd: Hwnd, buf: *mut u16, n: i32) -> i32;
        pub fn IsWindowVisible(hwnd: Hwnd) -> i32;
        pub fn GetWindowRect(hwnd: Hwnd, r: *mut Rect) -> i32;
    }
    #[link(name = "gdi32")]
    extern "system" {
        pub fn CreateCompatibleDC(dc: isize) -> isize;
        pub fn CreateCompatibleBitmap(dc: isize, w: i32, h: i32) -> isize;
        pub fn SelectObject(dc: isize, obj: isize) -> isize;
        pub fn BitBlt(dst: isize, x: i32, y: i32, w: i32, h: i32, src: isize, sx: i32, sy: i32, rop: u32) -> i32;
        pub fn GetDIBits(dc: isize, bmp: isize, start: u32, lines: u32, bits: *mut u8, bi: *mut BitmapInfo, usage: u32) -> i32;
        pub fn DeleteObject(obj: isize) -> i32;
        pub fn DeleteDC(dc: isize) -> i32;
    }
    pub const SRCCOPY: u32 = 0x00CC_0020;
    pub const CAPTUREBLT: u32 = 0x4000_0000;
}

/// Copia a região (x, y, largura, altura em pixels da área de trabalho) em RGBA.
#[cfg(windows)]
pub fn grab(region: [i32; 4], out: &mut Vec<u8>) -> Result<(u32, u32), String> {
    use win::*;
    let [x, y, w, h] = region;
    if w <= 0 || h <= 0 || w > 7680 || h > 4320 {
        return Err("região inválida".into());
    }
    unsafe {
        let screen = GetDC(0);
        if screen == 0 {
            return Err("sem acesso à tela".into());
        }
        let mem = CreateCompatibleDC(screen);
        let bmp = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(mem, bmp);
        let ok = BitBlt(mem, 0, 0, w, h, screen, x, y, SRCCOPY | CAPTUREBLT) != 0;
        let mut bi = BitmapInfo {
            header: BitmapInfoHeader { size: std::mem::size_of::<BitmapInfoHeader>() as u32, width: w, height: -h, planes: 1, bit_count: 32, compression: 0, size_image: 0, xppm: 0, yppm: 0, clr_used: 0, clr_important: 0 },
            colors: [0],
        };
        out.resize((w * h * 4) as usize, 0);
        let lines = if ok { GetDIBits(mem, bmp, 0, h as u32, out.as_mut_ptr(), &mut bi, 0) } else { 0 };
        SelectObject(mem, old);
        DeleteObject(bmp);
        DeleteDC(mem);
        ReleaseDC(0, screen);
        if lines == 0 {
            return Err("a captura da tela falhou".into());
        }
    }
    // BGRA -> RGBA, alfa cheio
    for p in out.chunks_exact_mut(4) {
        p.swap(0, 2);
        p[3] = 255;
    }
    Ok((w as u32, h as u32))
}

#[cfg(not(windows))]
pub fn grab(_region: [i32; 4], _out: &mut Vec<u8>) -> Result<(u32, u32), String> {
    Err("só no Windows".into())
}

/// Janela visível do Rekordbox: (x, y, largura, altura) na área de trabalho.
#[cfg(windows)]
pub fn find_rekordbox() -> Option<[i32; 4]> {
    use win::*;
    static FOUND: Mutex<Option<[i32; 4]>> = Mutex::new(None);
    extern "system" fn cb(hwnd: Hwnd, _: isize) -> i32 {
        unsafe {
            if IsWindowVisible(hwnd) == 0 {
                return 1;
            }
            let mut buf = [0u16; 256];
            let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), 256);
            let title = String::from_utf16_lossy(&buf[..n.max(0) as usize]).to_lowercase();
            if title.starts_with("rekordbox") {
                let mut r = Rect::default();
                if GetWindowRect(hwnd, &mut r) != 0 && r.right - r.left > 200 {
                    *FOUND.lock().unwrap() = Some([r.left, r.top, r.right - r.left, r.bottom - r.top]);
                    return 0;
                }
            }
        }
        1
    }
    *FOUND.lock().unwrap() = None;
    unsafe {
        EnumWindows(cb, 0);
    }
    *FOUND.lock().unwrap()
}

#[cfg(not(windows))]
pub fn find_rekordbox() -> Option<[i32; 4]> {
    None
}

/// Região sugerida dentro da janela do Rekordbox: a faixa de cima, onde ficam
/// as waveforms dos decks no modo Performance (ajustável no painel).
pub fn suggest(win: [i32; 4]) -> [i32; 4] {
    let [x, y, w, h] = win;
    [x + 8, y + (h as f32 * 0.09) as i32, w - 16, (h as f32 * 0.22) as i32]
}

impl ScreenCap {
    pub fn start(region: [i32; 4]) -> Self {
        let shot: Arc<Mutex<Shot>> = Arc::default();
        let stop = Arc::new(AtomicBool::new(false));
        let (s2, st2) = (shot.clone(), stop.clone());
        std::thread::Builder::new()
            .name("noisqueta-tela".into())
            .spawn(move || {
                let mut buf = Vec::new();
                let mut seq = 0u64;
                while !st2.load(Ordering::Relaxed) {
                    let t0 = Instant::now();
                    let r = grab(region, &mut buf);
                    if let Ok(mut s) = s2.lock() {
                        match r {
                            Ok((w, h)) => {
                                seq += 1;
                                s.w = w;
                                s.h = h;
                                std::mem::swap(&mut s.rgba, &mut buf);
                                s.seq = seq;
                                s.err = None;
                            }
                            Err(e) => s.err = Some(e),
                        }
                    }
                    // ~30 q/s, sem disputar o processador com o Rekordbox
                    std::thread::sleep(Duration::from_millis(33).saturating_sub(t0.elapsed()));
                }
            })
            .ok();
        Self { region, shot, stop }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn captura_um_pedaco_da_tela() {
        let mut buf = Vec::new();
        let (w, h) = grab([0, 0, 64, 32], &mut buf).expect("captura");
        assert_eq!((w, h), (64, 32));
        assert_eq!(buf.len(), 64 * 32 * 4);
        assert!(buf.chunks_exact(4).all(|p| p[3] == 255));
        assert!(grab([0, 0, 0, 10], &mut buf).is_err());
        let s = suggest([100, 50, 1600, 1000]);
        assert!(s[2] > 0 && s[3] > 0 && s[1] > 50);
    }
}
