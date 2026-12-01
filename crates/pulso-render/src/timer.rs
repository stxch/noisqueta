//! Tempo de GPU por etapa do quadro (telemetria).
//!
//! Usa marcas de tempo da GPU (`Features::TIMESTAMP_QUERY`) gravadas por um
//! passe de compute vazio entre as etapas: a diferença entre duas marcas é o
//! tempo da etapa no meio. A leitura é assíncrona (não espera a GPU): o
//! resultado de um quadro chega alguns quadros depois. Sem a feature no
//! adaptador, nada é medido e o app usa só o tempo de CPU.

use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;

pub const MAX_MARKS: u32 = 16;
const IDLE: u8 = 0;
const COPIED: u8 = 1;
const MAPPING: u8 = 2;
const READY: u8 = 3;

pub struct GpuTimer {
    set: wgpu::QuerySet,
    resolve: wgpu::Buffer,
    read: wgpu::Buffer,
    /// nanossegundos por tique
    period: f32,
    labels: Vec<&'static str>,
    /// rótulos do quadro que está sendo lido
    read_labels: Vec<&'static str>,
    state: Arc<AtomicU8>,
    /// o quadro atual vai ser lido (o anterior já foi entregue)
    capturing: bool,
}

/// Features a pedir ao criar o device (só o que o adaptador tem).
pub fn wanted_features(adapter: &wgpu::Adapter) -> wgpu::Features {
    adapter.features() & wgpu::Features::TIMESTAMP_QUERY
}

impl GpuTimer {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Option<Self> {
        if !device.features().contains(wgpu::Features::TIMESTAMP_QUERY) {
            return None;
        }
        let set = device.create_query_set(&wgpu::QuerySetDescriptor { label: Some("tempos"), ty: wgpu::QueryType::Timestamp, count: MAX_MARKS });
        let size = (MAX_MARKS as u64) * 8;
        let resolve = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("tempos-resolve"),
            size,
            usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let read = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("tempos-leitura"),
            size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        Some(Self {
            set,
            resolve,
            read,
            period: queue.get_timestamp_period(),
            labels: Vec::with_capacity(MAX_MARKS as usize),
            read_labels: Vec::new(),
            state: Arc::new(AtomicU8::new(IDLE)),
            capturing: false,
        })
    }

    /// Começo do quadro: só mede se o quadro anterior medido já foi lido.
    pub fn begin(&mut self, enc: &mut wgpu::CommandEncoder) {
        self.labels.clear();
        self.capturing = self.state.load(Ordering::Acquire) == IDLE;
        self.mark(enc, "inicio");
    }

    /// Marca o fim da etapa `label` (o tempo vai da marca anterior até aqui).
    pub fn mark(&mut self, enc: &mut wgpu::CommandEncoder, label: &'static str) {
        if !self.capturing || self.labels.len() as u32 >= MAX_MARKS {
            return;
        }
        let i = self.labels.len() as u32;
        let _ = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("marca"),
            timestamp_writes: Some(wgpu::ComputePassTimestampWrites { query_set: &self.set, beginning_of_pass_write_index: Some(i), end_of_pass_write_index: None }),
        });
        self.labels.push(label);
    }

    /// Fim do quadro, antes do submit: copia as marcas para leitura.
    pub fn end(&mut self, enc: &mut wgpu::CommandEncoder) {
        if !self.capturing || self.labels.len() < 2 {
            self.capturing = false;
            return;
        }
        let n = self.labels.len() as u32;
        enc.resolve_query_set(&self.set, 0..n, &self.resolve, 0);
        enc.copy_buffer_to_buffer(&self.resolve, 0, &self.read, 0, n as u64 * 8);
        self.read_labels = self.labels.clone();
        self.state.store(COPIED, Ordering::Release);
        self.capturing = false;
    }

    /// Depois do submit: pede o map e, quando pronto, devolve (etapa, ms).
    pub fn poll(&mut self, device: &wgpu::Device) -> Option<Vec<(&'static str, f32)>> {
        match self.state.load(Ordering::Acquire) {
            COPIED => {
                self.state.store(MAPPING, Ordering::Release);
                let st = self.state.clone();
                let n = self.read_labels.len() as u64 * 8;
                self.read.slice(..n).map_async(wgpu::MapMode::Read, move |r| st.store(if r.is_ok() { READY } else { IDLE }, Ordering::Release));
                None
            }
            MAPPING => {
                let _ = device.poll(wgpu::PollType::Poll);
                None
            }
            READY => {
                let n = self.read_labels.len();
                let ticks: Vec<u64> = {
                    let data = self.read.slice(..n as u64 * 8).get_mapped_range();
                    data.chunks_exact(8).map(|c| u64::from_le_bytes(c.try_into().unwrap())).collect()
                };
                self.read.unmap();
                self.state.store(IDLE, Ordering::Release);
                let mut out = Vec::with_capacity(n);
                for i in 1..n {
                    let d = ticks[i].saturating_sub(ticks[i - 1]);
                    out.push((self.read_labels[i], d as f32 * self.period / 1.0e6));
                }
                let total = ticks[n - 1].saturating_sub(ticks[0]) as f32 * self.period / 1.0e6;
                out.push(("gpu_total", total));
                Some(out)
            }
            _ => None,
        }
    }
}
