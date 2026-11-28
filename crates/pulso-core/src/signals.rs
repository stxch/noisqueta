//! Barramento de sinais (objeto `S` do web), publicado pela thread de áudio.

/// Retrato dos sinais de áudio. `Copy` e de tamanho fixo: passa entre threads
/// por triple buffer, sem alocação.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Signals {
    /// Envelopes normalizados (0..1.5).
    pub bass: f32,
    pub mid: f32,
    pub high: f32,
    /// Pulso do kick (1 no onset, decai com tau 0,12 s).
    pub beat: f32,
    /// Pulso da caixa (1 no onset, decai com tau 0,1 s).
    pub sn: f32,
    pub beat_count: u32,
    pub sn_count: u32,
    /// BPM estimado (0 enquanto não há 4 intervalos).
    pub bpm: f32,
    /// Nível bruto máximo das bandas (diagnóstico "sinal X%").
    pub raw: f32,
    /// Momento (s, relógio da análise) do último kick.
    pub last_beat_t: f64,
    /// Relógio da análise (s).
    pub t: f64,
    /// Tensão de build-up 0..1 (breakdown sem grave, riser, rolo de caixa).
    pub tension: f32,
    /// Contador de drops detectados (sobe 1 a cada drop).
    pub drops: u32,
}
