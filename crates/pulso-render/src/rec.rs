//! Captura para gravação: o quadro final (+ webcam em picture-in-picture) vira
//! NV12 na GPU e é lido por um anel de 3 buffers mapeados de forma assíncrona.
//! Se os 3 estiverem ocupados (encoder/disco atrasado), o quadro da gravação é
//! descartado — a saída ao vivo nunca espera pela gravação.

use super::{pipeline, Renderer, Target};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

const SLOTS: usize = 3;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SlotState {
    Free,
    /// cópia gravada no encoder, falta o map_async depois do submit
    Copied,
    Mapping,
}

struct Slot {
    buf: wgpu::Buffer,
    state: SlotState,
    ready: Arc<AtomicBool>,
    index: u64,
}

/// Retângulo do picture-in-picture em pixels do quadro gravado.
#[derive(Clone, Copy, Debug)]
pub struct PipRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

pub(crate) struct Rec {
    pub w: u32,
    pub h: u32,
    bpr: u32,
    rgba: Target,
    y_tex: wgpu::Texture,
    y_view: wgpu::TextureView,
    uv_tex: wgpu::Texture,
    uv_view: wgpu::TextureView,
    y_pipe: wgpu::RenderPipeline,
    uv_pipe: wgpu::RenderPipeline,
    src_bg: wgpu::BindGroup,
    pip: Option<(Target, wgpu::BindGroup)>,
    slots: Vec<Slot>,
    pub dropped: u64,
}

fn plane(device: &wgpu::Device, w: u32, h: u32, format: wgpu::TextureFormat, label: &str) -> (wgpu::Texture, wgpu::TextureView) {
    let t = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let v = t.create_view(&Default::default());
    (t, v)
}

fn pass_load<'a>(enc: &'a mut wgpu::CommandEncoder, view: &'a wgpu::TextureView, clear: bool) -> wgpu::RenderPass<'a> {
    enc.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("rec"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations { load: if clear { wgpu::LoadOp::Clear(wgpu::Color::BLACK) } else { wgpu::LoadOp::Load }, store: wgpu::StoreOp::Store },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
    })
}

impl Renderer {
    /// Começa a captura numa resolução (largura e altura pares).
    pub fn rec_begin(&mut self, w: u32, h: u32) {
        let (w, h) = (w.max(2) / 2 * 2, h.max(2) / 2 * 2);
        let d = &self.device;
        let rgba = super::target(d, w, h, "rec-rgba", wgpu::TextureUsages::empty());
        let (y_tex, y_view) = plane(d, w, h, wgpu::TextureFormat::R8Unorm, "rec-y");
        let (uv_tex, uv_view) = plane(d, w / 2, h / 2, wgpu::TextureFormat::Rg8Unorm, "rec-uv");
        let m = d.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("nv12"), source: wgpu::ShaderSource::Wgsl(include_str!("shaders/nv12.wgsl").into()) });
        let layout = d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("nv12"), bind_group_layouts: &[&self.lay.blit], push_constant_ranges: &[] });
        let y_pipe = pipeline(d, "nv12-y", &m, &layout, "vs_main", "fs_y", wgpu::TextureFormat::R8Unorm);
        let uv_pipe = pipeline(d, "nv12-uv", &m, &layout, "vs_main", "fs_uv", wgpu::TextureFormat::Rg8Unorm);
        let src_bg = self.blit_bind_group(&rgba.view);
        let bpr = w.div_ceil(256) * 256; // Y: w bytes por linha; UV: (w/2)·2 = w bytes
        let size = (bpr * h + bpr * (h / 2)) as u64;
        let slots = (0..SLOTS)
            .map(|_| Slot {
                buf: d.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("rec-leitura"),
                    size,
                    usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                    mapped_at_creation: false,
                }),
                state: SlotState::Free,
                ready: Arc::new(AtomicBool::new(false)),
                index: 0,
            })
            .collect();
        self.rec = Some(Rec { w, h, bpr, rgba, y_tex, y_view, uv_tex, uv_view, y_pipe, uv_pipe, src_bg, pip: None, slots, dropped: 0 });
    }

    pub fn rec_end(&mut self) {
        if let Some(r) = self.rec.take() {
            for s in &r.slots {
                if s.state == SlotState::Mapping {
                    let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
                }
            }
        }
    }

    pub fn rec_active(&self) -> bool {
        self.rec.is_some()
    }

    pub fn rec_size(&self) -> Option<(u32, u32)> {
        self.rec.as_ref().map(|r| (r.w, r.h))
    }

    pub fn rec_dropped(&self) -> u64 {
        self.rec.as_ref().map(|r| r.dropped).unwrap_or(0)
    }

    fn blit_bind_group(&self, view: &wgpu::TextureView) -> wgpu::BindGroup {
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("blit-src"),
            layout: &self.lay.blit,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        })
    }

    /// Atualiza a imagem do picture-in-picture (webcam), RGBA8.
    pub fn rec_set_pip(&mut self, w: u32, h: u32, rgba: &[u8]) {
        if self.rec.is_none() || rgba.len() < (w * h * 4) as usize {
            return;
        }
        let need_new = self.rec.as_ref().and_then(|r| r.pip.as_ref()).is_none_or(|(t, _)| t.tex.width() != w || t.tex.height() != h);
        if need_new {
            let t = super::target(&self.device, w, h, "pip", wgpu::TextureUsages::COPY_DST);
            let bg = self.blit_bind_group(&t.view);
            if let Some(r) = self.rec.as_mut() {
                r.pip = Some((t, bg));
            }
        }
        if let Some((t, _)) = self.rec.as_ref().and_then(|r| r.pip.as_ref()) {
            self.queue.write_texture(
                t.tex.as_image_copy(),
                rgba,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4 * w), rows_per_image: None },
                wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            );
        }
    }

    pub fn rec_clear_pip(&mut self) {
        if let Some(r) = self.rec.as_mut() {
            r.pip = None;
        }
    }

    /// Grava o quadro atual (já renderizado em `final`) para a gravação.
    /// Devolve `false` se não havia buffer livre (quadro da gravação descartado).
    pub fn rec_capture(&mut self, enc: &mut wgpu::CommandEncoder, index: u64, pip: Option<PipRect>) -> bool {
        if !self.blit_pipes.contains_key(&super::FORMAT) {
            let p = pipeline(&self.device, "blit", &self.blit_module, &self.blit_layout, "vs_blit", "fs_blit", super::FORMAT);
            self.blit_pipes.insert(super::FORMAT, p);
        }
        let Some(r) = self.rec.as_mut() else { return false };
        let Some(slot) = r.slots.iter_mut().find(|s| s.state == SlotState::Free) else {
            r.dropped += 1;
            return false;
        };
        let blit = &self.blit_pipes[&super::FORMAT];
        {
            // quadro final escalado para a resolução da gravação
            let mut p = pass_load(enc, &r.rgba.view, true);
            p.set_pipeline(blit);
            p.set_bind_group(0, &self.g.final_, &[]);
            p.draw(0..3, 0..1);
        }
        if let (Some(rect), Some((_, bg))) = (pip, r.pip.as_ref()) {
            let mut p = pass_load(enc, &r.rgba.view, false);
            p.set_viewport(rect.x, rect.y, rect.w, rect.h, 0.0, 1.0);
            p.set_pipeline(blit);
            p.set_bind_group(0, bg, &[]);
            p.draw(0..3, 0..1);
        }
        for (view, pipe) in [(&r.y_view, &r.y_pipe), (&r.uv_view, &r.uv_pipe)] {
            let mut p = pass_load(enc, view, true);
            p.set_pipeline(pipe);
            p.set_bind_group(0, &r.src_bg, &[]);
            p.draw(0..3, 0..1);
        }
        let y_bytes = (r.bpr * r.h) as u64;
        enc.copy_texture_to_buffer(
            r.y_tex.as_image_copy(),
            wgpu::TexelCopyBufferInfo { buffer: &slot.buf, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(r.bpr), rows_per_image: Some(r.h) } },
            wgpu::Extent3d { width: r.w, height: r.h, depth_or_array_layers: 1 },
        );
        enc.copy_texture_to_buffer(
            r.uv_tex.as_image_copy(),
            wgpu::TexelCopyBufferInfo { buffer: &slot.buf, layout: wgpu::TexelCopyBufferLayout { offset: y_bytes, bytes_per_row: Some(r.bpr), rows_per_image: Some(r.h / 2) } },
            wgpu::Extent3d { width: r.w / 2, height: r.h / 2, depth_or_array_layers: 1 },
        );
        slot.state = SlotState::Copied;
        slot.index = index;
        true
    }

    /// Depois do `submit` do quadro: pede o mapeamento dos buffers copiados.
    pub fn rec_after_submit(&mut self) {
        let Some(r) = self.rec.as_mut() else { return };
        for s in r.slots.iter_mut().filter(|s| s.state == SlotState::Copied) {
            s.ready.store(false, Ordering::Release);
            let flag = s.ready.clone();
            s.buf.slice(..).map_async(wgpu::MapMode::Read, move |res| {
                if res.is_ok() {
                    flag.store(true, Ordering::Release);
                }
            });
            s.state = SlotState::Mapping;
        }
    }

    /// Entrega os quadros já lidos, em ordem, como NV12 compacto (`out` é reaproveitado).
    /// `f(índice, nv12)` é chamado para cada quadro pronto.
    pub fn rec_poll(&mut self, out: &mut Vec<u8>, mut f: impl FnMut(u64, &[u8])) {
        let _ = self.device.poll(wgpu::PollType::Poll);
        let Some(r) = self.rec.as_mut() else { return };
        let (w, h, bpr) = (r.w as usize, r.h as usize, r.bpr as usize);
        loop {
            // o mais antigo pronto primeiro
            let Some(i) = (0..r.slots.len())
                .filter(|&i| r.slots[i].state == SlotState::Mapping && r.slots[i].ready.load(Ordering::Acquire))
                .min_by_key(|&i| r.slots[i].index)
            else {
                break;
            };
            let s = &mut r.slots[i];
            {
                let data = s.buf.slice(..).get_mapped_range();
                out.clear();
                for row in 0..h {
                    out.extend_from_slice(&data[row * bpr..row * bpr + w]);
                }
                let uv0 = bpr * h;
                for row in 0..h / 2 {
                    out.extend_from_slice(&data[uv0 + row * bpr..uv0 + row * bpr + w]);
                }
            }
            s.buf.unmap();
            s.state = SlotState::Free;
            f(s.index, out);
        }
    }
}
