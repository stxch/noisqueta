//! IA do tema Spectral (opcional): pessoas + esqueleto com o RTMO-s
//! (OpenMMLab, Apache-2.0) no ONNX Runtime (MIT), pela placa de vídeo do
//! Windows (DirectML) ou, se não der, no processador com 1 núcleo.
//!
//! Nada disto existe sem o tema Spectral no ar com o nível "caixas"/"pose":
//! a biblioteca e o modelo ficam em `%APPDATA%\NOISQUETA\modelos` (baixados
//! sob demanda), a thread só nasce aqui e morre no `Drop`.
//!
//! Fila de 1: o app entrega sempre o quadro mais novo; se a thread está
//! ocupada, o quadro é ignorado (nunca acumula atraso).

use crate::vision::{Det, KP};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

pub const MODEL: &str = "rtmo-s.onnx";
pub const ORT_DLL: &str = "onnxruntime.dll";
const SIZE: usize = 640;

pub fn models_dir() -> PathBuf {
    pulso_core::Params::config_path().parent().map(|d| d.join("modelos")).unwrap_or_else(|| PathBuf::from("modelos"))
}

/// Biblioteca e modelo presentes?
pub fn installed(dir: &Path) -> bool {
    dir.join(MODEL).is_file() && dir.join(ORT_DLL).is_file()
}

#[derive(Default)]
pub struct Output {
    pub seq: u64,
    pub dets: Vec<Det>,
    /// Tempo da última inferência (ms) e média.
    pub ms: f32,
    pub ms_avg: f32,
    /// "DirectML" ou "processador"; vazio enquanto carrega.
    pub backend: String,
    pub err: Option<String>,
}

struct Input {
    w: u32,
    h: u32,
    nv12: bool,
    buf: Vec<u8>,
    fresh: bool,
}

struct Shared {
    input: Mutex<Input>,
    cv: Condvar,
    busy: AtomicBool,
    stop: AtomicBool,
    out: Mutex<Output>,
}

pub struct Detector {
    sh: Arc<Shared>,
    /// Intervalo mínimo entre inferências (cadência alvo).
    pub interval: Arc<Mutex<Duration>>,
}

impl Drop for Detector {
    fn drop(&mut self) {
        self.sh.stop.store(true, Ordering::Relaxed);
        self.sh.cv.notify_all();
    }
}

impl Detector {
    pub fn start(dir: PathBuf, fps: f32, force_cpu: bool) -> Self {
        let sh = Arc::new(Shared {
            input: Mutex::new(Input { w: 0, h: 0, nv12: false, buf: Vec::new(), fresh: false }),
            cv: Condvar::new(),
            busy: AtomicBool::new(true),
            stop: AtomicBool::new(false),
            out: Mutex::new(Output::default()),
        });
        let interval = Arc::new(Mutex::new(Duration::from_secs_f32(1.0 / fps.max(1.0))));
        let (s2, iv) = (sh.clone(), interval.clone());
        std::thread::Builder::new()
            .name("nqt-visao".into())
            .spawn(move || {
                lower_priority();
                if let Err(e) = run(&s2, &dir, &iv, force_cpu) {
                    log::warn!("visão: {e}");
                    s2.out.lock().unwrap().err = Some(e);
                }
                s2.busy.store(true, Ordering::Relaxed);
            })
            .ok();
        Self { sh, interval }
    }

    /// Oferece um quadro. Copia só se a thread estiver livre.
    pub fn offer(&self, buf: &[u8], w: u32, h: u32, nv12: bool) -> bool {
        if self.sh.busy.load(Ordering::Relaxed) {
            return false;
        }
        if let Ok(mut i) = self.sh.input.try_lock() {
            i.buf.clear();
            i.buf.extend_from_slice(buf);
            (i.w, i.h, i.nv12, i.fresh) = (w, h, nv12, true);
            self.sh.busy.store(true, Ordering::Relaxed);
            self.sh.cv.notify_one();
            return true;
        }
        false
    }

    pub fn with_output<R>(&self, f: impl FnOnce(&Output) -> R) -> R {
        f(&self.sh.out.lock().unwrap())
    }
}

#[cfg(windows)]
fn lower_priority() {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentThread() -> isize;
        fn SetThreadPriority(h: isize, p: i32) -> i32;
    }
    // abaixo do normal: o áudio, o render e o Rekordbox vêm antes
    unsafe {
        SetThreadPriority(GetCurrentThread(), -1);
    }
}
#[cfg(not(windows))]
fn lower_priority() {}

fn run(sh: &Shared, dir: &Path, iv: &Mutex<Duration>, force_cpu: bool) -> Result<(), String> {
    let t0 = Instant::now();
    let env = ort::init_from(dir.join(ORT_DLL)).map_err(|e| format!("ONNX Runtime: {e}"))?.with_name("noisqueta").build().map_err(|e| e.to_string())?;
    let open = |dml: bool| -> Result<ort::session::Session, String> {
        let mut b = ort::session::Session::builder(&env).map_err(|e| e.to_string())?;
        b = b.with_intra_threads(1).map_err(|e| e.to_string())?;
        if dml {
            b = b.with_execution_providers([{ let mut e = ort::ep::DirectML::default(); if let Some(d) = std::env::var("NOISQUETA_DML").ok().and_then(|v| v.parse().ok()) { e = e.with_device_id(d); } e.build().error_on_failure() }]).map_err(|e| e.to_string())?;
        }
        b.commit_from_file(dir.join(MODEL)).map_err(|e| e.to_string())
    };
    let (mut sess, backend) = match (!force_cpu).then(|| open(true)) {
        Some(Ok(s)) => (s, "DirectML"),
        _ => (open(false)?, "processador"),
    };
    log::info!("visão: RTMO-s carregado em {:.0} ms ({backend})", t0.elapsed().as_secs_f32() * 1000.0);
    sh.out.lock().unwrap().backend = backend.into();
    let mut tensor = vec![0f32; 3 * SIZE * SIZE];
    let mut seq = 0u64;
    let mut avg = 0.0f32;
    let mut last = Instant::now() - Duration::from_secs(1);
    sh.busy.store(false, Ordering::Relaxed);
    while !sh.stop.load(Ordering::Relaxed) {
        // espera um quadro
        let (w, h, scale) = {
            let mut i = sh.input.lock().unwrap();
            while !i.fresh && !sh.stop.load(Ordering::Relaxed) {
                i = sh.cv.wait_timeout(i, Duration::from_millis(200)).unwrap().0;
            }
            if sh.stop.load(Ordering::Relaxed) {
                break;
            }
            i.fresh = false;
            let s = prep(&i.buf, i.w, i.h, i.nv12, &mut tensor);
            (i.w, i.h, s)
        };
        let t = Instant::now();
        let dets = infer(&mut sess, &tensor, w, h, scale)?;
        // 1ª vez na placa: confere com o processador (alguns drivers de vídeo
        // integrado devolvem lixo no DirectML; aí a IA fica desligada nesta máquina)
        if seq == 0 && backend == "DirectML" {
            let mut cpu = open(false)?;
            let want = infer(&mut cpu, &tensor, w, h, scale)?;
            let same = want.len() == dets.len() && want.iter().all(|x| dets.iter().any(|y| iou(&x.b, &y.b) > 0.6));
            if !same {
                return Err(format!("a IA nesta placa de vídeo não confere com o processador ({} × {} pessoas); usando só contornos", dets.len(), want.len()));
            }
        }
        let ms = t.elapsed().as_secs_f32() * 1000.0;
        avg = if seq == 0 { ms } else { avg * 0.8 + ms * 0.2 };
        seq += 1;
        {
            let mut o = sh.out.lock().unwrap();
            o.seq = seq;
            o.dets = dets;
            o.ms = ms;
            o.ms_avg = avg;
        }
        // cadência: não passa do alvo
        let want = *iv.lock().unwrap();
        let since = last.elapsed();
        if since < want {
            std::thread::sleep(want - since);
        }
        last = Instant::now();
        sh.busy.store(false, Ordering::Relaxed);
    }
    Ok(())
}

fn iou(a: &[f32; 4], b: &[f32; 4]) -> f32 {
    let ix = (a[2].min(b[2]) - a[0].max(b[0])).max(0.0);
    let iy = (a[3].min(b[3]) - a[1].max(b[1])).max(0.0);
    let i = ix * iy;
    let u = (a[2] - a[0]) * (a[3] - a[1]) + (b[2] - b[0]) * (b[3] - b[1]) - i;
    if u > 0.0 { i / u } else { 0.0 }
}

fn infer(sess: &mut ort::session::Session, tensor: &[f32], w: u32, h: u32, scale: f32) -> Result<Vec<Det>, String> {
    let input = ort::value::TensorRef::from_array_view(([1usize, 3, SIZE, SIZE], tensor)).map_err(|e| e.to_string())?;
    let outs = sess.run(ort::inputs![input]).map_err(|e| e.to_string())?;
    let (ds, dv) = outs[0].try_extract_tensor::<f32>().map_err(|e| e.to_string())?;
    let (_, kv) = outs[1].try_extract_tensor::<f32>().map_err(|e| e.to_string())?;
    let n = ds.get(1).copied().unwrap_or(0).max(0) as usize;
    let mut dets = Vec::new();
    for k in 0..n {
        let d = &dv[k * 5..k * 5 + 5];
        if d[4] < 0.35 {
            continue;
        }
        let fx = |x: f32| (x / scale / w as f32).clamp(0.0, 1.0);
        let fy = |y: f32| (y / scale / h as f32).clamp(0.0, 1.0);
        let kp_at = |j: usize| {
            let o = (k * 17 + j) * 3;
            [fx(kv[o]), fy(kv[o + 1]), kv[o + 2].clamp(0.0, 1.0)]
        };
        // COCO → os 12 do tema
        let idx = [5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 0];
        let mut kp = [[0.0f32; 3]; KP];
        for (m, &j) in idx.iter().enumerate() {
            kp[m] = kp_at(j);
        }
        let (a, b) = (kp[0], kp[1]);
        kp[11] = [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5, a[2].min(b[2])];
        dets.push(Det { b: [fx(d[0]), fy(d[1]), fx(d[2]), fy(d[3])], conf: d[4], kp: Some(kp) });
    }
    Ok(dets)
}

/// Quadro (RGBA ou NV12) → tensor 1×3×640×640 BGR 0..255, encaixado no canto
/// superior esquerdo com cinza 114 (como o "BottomupResize" do modelo).
/// Devolve a escala aplicada.
fn prep(buf: &[u8], w: u32, h: u32, nv12: bool, out: &mut [f32]) -> f32 {
    let (wu, hu) = (w as usize, h as usize);
    out.fill(114.0);
    if wu == 0 || hu == 0 || buf.len() < if nv12 { wu * hu * 3 / 2 } else { wu * hu * 4 } {
        return 1.0;
    }
    let s = (SIZE as f32 / w as f32).min(SIZE as f32 / h as f32);
    let (tw, th) = (((w as f32 * s) as usize).min(SIZE), ((h as f32 * s) as usize).min(SIZE));
    let plane = SIZE * SIZE;
    for y in 0..th {
        let sy = ((y as f32 + 0.5) / s) as usize;
        let sy = sy.min(hu - 1);
        for x in 0..tw {
            let sx = (((x as f32 + 0.5) / s) as usize).min(wu - 1);
            let (r, g, b) = if nv12 {
                let yy = buf[sy * wu + sx] as f32 - 16.0;
                let c = wu * hu + (sy / 2) * wu + (sx / 2) * 2;
                let (cb, cr) = (buf[c] as f32 - 128.0, buf[c + 1] as f32 - 128.0);
                let yl = yy * 1.164;
                (yl + 1.596 * cr, yl - 0.392 * cb - 0.813 * cr, yl + 2.017 * cb)
            } else {
                let o = (sy * wu + sx) * 4;
                (buf[o] as f32, buf[o + 1] as f32, buf[o + 2] as f32)
            };
            let i = y * SIZE + x;
            out[i] = b.clamp(0.0, 255.0);
            out[plane + i] = g.clamp(0.0, 255.0);
            out[2 * plane + i] = r.clamp(0.0, 255.0);
        }
    }
    s
}

/// Teste de bancada: `pulso --visao <imagem> [--cpu]` (mede e imprime as detecções).
pub fn bench(args: &[String]) -> Result<(), String> {
    let path = args.iter().find(|a| !a.starts_with("--")).ok_or("uso: --visao <imagem> [--cpu] [--pasta dir]")?;
    let cpu = args.iter().any(|a| a == "--cpu");
    let dir = args.iter().position(|a| a == "--pasta").and_then(|i| args.get(i + 1)).map(PathBuf::from).unwrap_or_else(models_dir);
    let img = image::open(path).map_err(|e| e.to_string())?.to_rgba8();
    let d = Detector::start(dir, 30.0, cpu);
    let mut got = 0;
    let t0 = Instant::now();
    while got < 12 && t0.elapsed() < Duration::from_secs(60) {
        if let Some(e) = d.with_output(|o| o.err.clone()) {
            return Err(e);
        }
        d.offer(img.as_raw(), img.width(), img.height(), false);
        let s = d.with_output(|o| o.seq);
        if s > got {
            got = s;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    d.with_output(|o| {
        println!("backend {} | última {:.1} ms | média {:.1} ms | {} pessoas", o.backend, o.ms, o.ms_avg, o.dets.len());
        for x in &o.dets {
            println!("  conf {:.2} caixa {:.2} {:.2} {:.2} {:.2} | ombros {:.2},{:.2} {:.2},{:.2}", x.conf, x.b[0], x.b[1], x.b[2], x.b[3], x.kp.unwrap()[0][0], x.kp.unwrap()[0][1], x.kp.unwrap()[1][0], x.kp.unwrap()[1][1]);
        }
    });
    Ok(())
}

/// Baixa a IA (ONNX Runtime com DirectML do NuGet da Microsoft e o RTMO-s da
/// OpenMMLab) para `dir`, numa thread, com `curl.exe` e `tar.exe` do Windows.
/// `state` recebe o andamento ("" = pronto; começa com "erro:" se falhar).
pub fn install(dir: PathBuf, state: Arc<Mutex<String>>) {
    const ORT_URL: &str = "https://www.nuget.org/api/v2/package/Microsoft.ML.OnnxRuntime.DirectML/1.24.4";
    const MODEL_URL: &str = "https://download.openmmlab.com/mmpose/v1/projects/rtmo/onnx_sdk/rtmo-s_8xb32-600e_body7-640x640-dac2bf74_20231211.zip";
    std::thread::spawn(move || {
        let set = |s: &str| *state.lock().unwrap() = s.to_string();
        let r = (|| -> Result<(), String> {
            let tmp = dir.join("baixando");
            std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
            let get = |url: &str, to: &Path| -> Result<(), String> {
                let mut c = std::process::Command::new("curl.exe");
                c.args(["-sSfL", "--retry", "2", "-o"]).arg(to).arg(url);
                hide(&mut c);
                let o = c.output().map_err(|e| format!("curl: {e}"))?;
                if !o.status.success() {
                    return Err(String::from_utf8_lossy(&o.stderr).trim().to_string());
                }
                Ok(())
            };
            let untar = |zip: &Path, what: &str| -> Result<(), String> {
                let mut c = std::process::Command::new("tar.exe");
                c.arg("-xf").arg(zip).arg("-C").arg(&tmp).arg(what);
                hide(&mut c);
                let o = c.output().map_err(|e| format!("tar: {e}"))?;
                if !o.status.success() {
                    return Err(String::from_utf8_lossy(&o.stderr).trim().to_string());
                }
                Ok(())
            };
            set("baixando o ONNX Runtime (~12 MB)…");
            let z1 = tmp.join("ort.zip");
            get(ORT_URL, &z1)?;
            untar(&z1, "runtimes/win-x64/native/onnxruntime.dll")?;
            set("baixando o modelo RTMO-s (~36 MB)…");
            let z2 = tmp.join("rtmo.zip");
            get(MODEL_URL, &z2)?;
            untar(&z2, "rtmo-s/end2end.onnx")?;
            std::fs::rename(tmp.join("runtimes/win-x64/native/onnxruntime.dll"), dir.join(ORT_DLL)).map_err(|e| e.to_string())?;
            std::fs::rename(tmp.join("rtmo-s/end2end.onnx"), dir.join(MODEL)).map_err(|e| e.to_string())?;
            std::fs::write(
                dir.join("LEIA-ME.txt"),
                "IA do tema Spectral (opcional, baixada pelo NOISQUETA):\r\n\
                 - onnxruntime.dll: ONNX Runtime 1.24.4 com DirectML (Microsoft, licença MIT), de nuget.org.\r\n\
                 - rtmo-s.onnx: RTMO-s (OpenMMLab MMPose, licença Apache-2.0), de download.openmmlab.com.\r\n\
                 Roda só no seu PC; nada é enviado para a internet. Apague esta pasta para remover.\r\n",
            )
            .ok();
            std::fs::remove_dir_all(&tmp).ok();
            Ok(())
        })();
        match r {
            Ok(()) => set(""),
            Err(e) => set(&format!("erro: {e}")),
        }
    });
}

fn hide(c: &mut std::process::Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
}
