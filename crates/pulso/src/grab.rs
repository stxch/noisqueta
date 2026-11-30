//! Cópia pequena do quadro final para a CPU (preview no celular).
//!
//! Só trabalha enquanto alguém está olhando: a cada ~100 ms o `final` é
//! desenhado numa textura 512×288, copiado para um buffer e lido no quadro
//! seguinte (sem esperar a GPU). Custa ~0,6 MB por cópia.

use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const W: u32 = 512;
pub const H: u32 = 288;
const IDLE: u8 = 0;
const COPIED: u8 = 1;
const MAPPING: u8 = 2;
const READY: u8 = 3;

pub struct Grab {
    view: wgpu::TextureView,
    tex: wgpu::Texture,
    buf: wgpu::Buffer,
    state: Arc<AtomicU8>,
    last: Instant,
}

impl Grab {
    pub fn new(device: &wgpu::Device) -> Self {
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("preview-celular"),
            size: wgpu::Extent3d { width: W, height: H, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = tex.create_view(&Default::default());
        let buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("preview-celular-buf"),
            size: (W * 4 * H) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        Self { view, tex, buf, state: Arc::new(AtomicU8::new(IDLE)), last: Instant::now() - Duration::from_secs(1) }
    }

    /// Antes do submit: grava a cópia, se for hora.
    pub fn capture(&mut self, r: &mut pulso_render::Renderer, enc: &mut wgpu::CommandEncoder) {
        if self.state.load(Ordering::Acquire) != IDLE || self.last.elapsed() < Duration::from_millis(100) {
            return;
        }
        self.last = Instant::now();
        r.blit(enc, &self.view, wgpu::TextureFormat::Rgba8Unorm);
        enc.copy_texture_to_buffer(
            self.tex.as_image_copy(),
            wgpu::TexelCopyBufferInfo { buffer: &self.buf, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(W * 4), rows_per_image: Some(H) } },
            wgpu::Extent3d { width: W, height: H, depth_or_array_layers: 1 },
        );
        self.state.store(COPIED, Ordering::Release);
    }

    /// Depois do submit: pede o map; quando pronto, entrega os pixels RGBA.
    pub fn after_submit(&mut self, device: &wgpu::Device, mut out: impl FnMut(&[u8])) {
        match self.state.load(Ordering::Acquire) {
            COPIED => {
                self.state.store(MAPPING, Ordering::Release);
                let st = self.state.clone();
                self.buf.slice(..).map_async(wgpu::MapMode::Read, move |r| st.store(if r.is_ok() { READY } else { IDLE }, Ordering::Release));
            }
            MAPPING => {
                let _ = device.poll(wgpu::PollType::Poll);
            }
            READY => {
                {
                    let data = self.buf.slice(..).get_mapped_range();
                    out(&data);
                }
                self.buf.unmap();
                self.state.store(IDLE, Ordering::Release);
            }
            _ => {}
        }
    }
}
