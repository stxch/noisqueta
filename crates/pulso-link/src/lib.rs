//! Ableton Link: BPM e fase da batida vindos do Rekordbox (botão LINK no modo
//! Performance) ou de qualquer app com Link na mesma rede.
//!
//! O Pulso só escuta: nunca muda o tempo da sessão. `poll()` é chamado uma vez
//! por quadro na thread principal (captura o estado da sessão "de app", que é a
//! forma indicada fora da thread de áudio) e não aloca.

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LinkInfo {
    /// Link ligado no Pulso.
    pub enabled: bool,
    /// Quantos outros apps estão na sessão.
    pub peers: u64,
    pub bpm: f64,
    /// Batida contínua no momento em que o quadro vai aparecer na tela.
    pub beat: f64,
    /// Fase dentro do compasso (0..quantum).
    pub phase: f64,
    pub playing: bool,
}

impl LinkInfo {
    /// Link manda no tempo quando está ligado e há alguém na sessão.
    pub fn active(&self) -> bool {
        self.enabled && self.peers > 0 && self.bpm > 0.0
    }
}

pub struct Link {
    #[cfg(feature = "link")]
    link: rusty_link::AblLink,
    #[cfg(feature = "link")]
    state: rusty_link::SessionState,
    /// Batidas por compasso.
    pub quantum: f64,
    /// Quanto à frente olhar (latência entre renderizar e a luz sair do projetor).
    pub latency_us: i64,
    enabled: bool,
}

impl Default for Link {
    fn default() -> Self {
        Self::new()
    }
}

impl Link {
    pub fn new() -> Self {
        Self {
            #[cfg(feature = "link")]
            link: rusty_link::AblLink::new(120.0),
            #[cfg(feature = "link")]
            state: rusty_link::SessionState::new(),
            quantum: 4.0,
            latency_us: 20_000,
            enabled: false,
        }
    }

    /// O Pulso foi compilado com o Link?
    pub fn available() -> bool {
        cfg!(feature = "link")
    }

    pub fn set_enabled(&mut self, on: bool) {
        if on == self.enabled {
            return;
        }
        self.enabled = on;
        #[cfg(feature = "link")]
        {
            self.link.enable(on);
            self.link.enable_start_stop_sync(on);
        }
        if Self::available() {
            log::info!("Ableton Link {}", if on { "ligado" } else { "desligado" });
        }
    }

    pub fn poll(&mut self) -> LinkInfo {
        #[cfg(feature = "link")]
        if self.enabled {
            self.link.capture_app_session_state(&mut self.state);
            let t = self.link.clock_micros() + self.latency_us;
            return LinkInfo {
                enabled: true,
                peers: self.link.num_peers(),
                bpm: self.state.tempo(),
                beat: self.state.beat_at_time(t, self.quantum),
                phase: self.state.phase_at_time(t, self.quantum),
                playing: self.state.is_playing(),
            };
        }
        LinkInfo { enabled: self.enabled, ..Default::default() }
    }

    /// Só para testes e para o simulador: muda o tempo da sessão.
    pub fn set_tempo(&mut self, bpm: f64) {
        #[cfg(feature = "link")]
        {
            self.link.capture_app_session_state(&mut self.state);
            let t = self.link.clock_micros();
            self.state.set_tempo(bpm, t);
            self.link.commit_app_session_state(&self.state);
        }
        #[cfg(not(feature = "link"))]
        let _ = bpm;
    }
}

#[cfg(all(test, feature = "link"))]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    /// Dois peers no mesmo processo se encontram pela rede local e o segundo
    /// adota o tempo da sessão. Precisa de rede (multicast); roda com --ignored.
    #[test]
    #[ignore]
    fn dois_peers_compartilham_o_tempo() {
        let mut a = Link::new();
        a.set_enabled(true);
        a.set_tempo(133.0);
        let mut b = Link::new();
        b.set_enabled(true);
        let t0 = Instant::now();
        let mut info = b.poll();
        while t0.elapsed() < Duration::from_secs(5) && !(info.peers > 0 && (info.bpm - 133.0).abs() < 0.01) {
            std::thread::sleep(Duration::from_millis(50));
            info = b.poll();
        }
        assert!(info.peers > 0, "não achou o outro peer");
        assert!((info.bpm - 133.0).abs() < 0.01, "bpm {}", info.bpm);
        let (ia, ib) = (a.poll(), b.poll());
        assert!((ia.beat - ib.beat).abs() < 0.05, "fases diferentes: {} x {}", ia.beat, ib.beat);
    }
}
