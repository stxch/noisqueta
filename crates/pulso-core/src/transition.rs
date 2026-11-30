//! Transições entre temas (objeto `TR`, `TRN`, `PAIRS`, `setTheme`,
//! `startTransition` e a parte de `onBeat` do index.html).

use crate::params::{Params, ThemeParams};
use crate::themes::{ThemeId, ORDER};

/// Os 12 modos do FS_TR: nome e descrição.
pub const TRN: [(&str, &str); 12] = [
    ("Queima de flash", "Os brancos estouram até a tela ficar branca e o novo tema surge do clarão."),
    ("Dissolução em grão", "Pixel a pixel, como um xerox sendo trocado; acelera a cada kick."),
    ("Derretimento de calor", "As partes claras derretem primeiro, com borda em brasa nas cores do tema novo."),
    ("Rasgo de fita", "Faixas horizontais trocam aos poucos, com RGB vazando e chiado de VHS."),
    ("Lente olho de peixe", "O tema antigo é sugado pelo centro e o novo abre numa íris com lente."),
    ("Onda de choque", "Um anel sai do centro empurrando a imagem; o kick aumenta a onda."),
    ("TV desligando", "O antigo colapsa numa linha e num ponto, como TV de tubo, e o novo liga."),
    ("Derretimento líquido", "Os dois temas escorrem um dentro do outro com as cores girando."),
    ("Mosaico", "A imagem quebra em blocos cada vez maiores e remonta no tema novo."),
    ("Respiração", "A tela escurece e clareia no ritmo, e o tema troca no fôlego mais fundo."),
    ("Cortina de fumaça", "Fumaça sobe do chão, cobre o palco e se abre no tema novo."),
    ("Revelar no drop", "O antigo afunda num túnel escuro e o novo estoura no fim, como um drop."),
];

/// Pares que conversam (`PAIRS`): grão/flash ligam Xerox e Analógico,
/// calor/lente ligam o like simas, líquido/onda ligam o Psicodélico.
pub fn pairs(a: ThemeId, b: ThemeId) -> &'static [u8] {
    use ThemeId::*;
    match (a, b) {
        (Xerox, Simas) => &[2, 0],
        (Simas, Xerox) => &[0, 1],
        (Xerox, Analog) => &[1, 6],
        (Analog, Xerox) => &[1, 8],
        (Simas, Analog) => &[4, 6],
        (Analog, Simas) => &[4, 0],
        (Xerox, Psy) => &[7, 5],
        (Psy, Xerox) => &[1, 5],
        (Simas, Psy) => &[2, 7],
        (Psy, Simas) => &[2, 4],
        (Analog, Psy) => &[5, 7],
        (Psy, Analog) => &[3, 8],
        // Visão Noturna: grão, fita e TV de tubo, transições de câmera
        // família Câmera: grão, fita e TV de tubo
        (a, b) if a.is_camera() || b.is_camera() => &[1, 3, 6, 10],
        _ => &[0, 1, 3, 5, 9, 10],
    }
}

/// Próximo tema dentro de `pool` (vazio = todos), na ordem das teclas.
pub fn next_in(pool: &[ThemeId], t: ThemeId) -> ThemeId {
    if pool.is_empty() {
        return next_theme(t, 1);
    }
    match pool.iter().position(|x| *x == t) {
        Some(i) => pool[(i + 1) % pool.len()],
        None => pool[0],
    }
}

/// Próximo tema na ordem das teclas.
pub fn next_theme(t: ThemeId, step: i32) -> ThemeId {
    let i = ORDER.iter().position(|x| *x == t).unwrap_or(0) as i32;
    ORDER[(i + step).rem_euclid(ORDER.len() as i32) as usize]
}

#[derive(Clone, Debug)]
pub struct Transitions {
    pub active: bool,
    pub from: ThemeId,
    /// Ajustes do tema antigo no momento da troca (`TR.prm`).
    pub from_params: ThemeParams,
    /// Progresso 0..1 (linear).
    pub p: f32,
    /// Duração em segundos.
    pub dur: f32,
    pub mode: u8,
    /// Tema esperando o próximo kick.
    pub pending: Option<ThemeId>,
    /// Batidas desde a última troca automática.
    pub since_theme: u32,
    /// Com Ableton Link: batida (da sessão) em que a transição começou.
    /// O progresso passa a ser medido em batidas e termina exatamente na batida.
    pub start_beat: Option<f64>,
    /// Duração em batidas (com Link).
    pub beats: f32,
    /// Temas permitidos na troca automática (bloco do set); vazio = todos.
    pub pool: Vec<ThemeId>,
    /// Phrase Sync: batida do Link que o DJ marcou como começo de frase.
    pub phrase_offset: i64,
    /// Última batida do Link vista (para o Phrase Sync).
    pub last_link_beat: Option<i64>,
    /// Temas recentes (anti-repetição na troca automática).
    pub recent: Vec<ThemeId>,
    last_mode: Option<u8>,
    rng: u64,
}

impl Default for Transitions {
    fn default() -> Self {
        Self {
            active: false,
            from: ThemeId::Xerox,
            from_params: ThemeParams::default(),
            p: 0.0,
            dur: 1.0,
            mode: 0,
            pending: None,
            since_theme: 0,
            pool: Vec::new(),
            phrase_offset: 0,
            last_link_beat: None,
            recent: Vec::new(),
            last_mode: None,
            start_beat: None,
            beats: 2.0,
            rng: 0x2545F4914F6CDD1D,
        }
    }
}

impl Transitions {
    fn rand(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        (self.rng >> 40) as f32 / (1u64 << 24) as f32
    }

    /// `pickMode`: modo fixo escolhido no painel, ou um dos pares que combinam.
    pub fn pick_mode(&mut self, p: &Params, a: ThemeId, b: ThemeId) -> u8 {
        if let Ok(m) = p.tr_mode.parse::<u8>() {
            return m.min(TRN.len() as u8 - 1);
        }
        let l = pairs(a, b);
        // anti-repetição: não repete a mesma transição duas vezes seguidas
        let opts: Vec<u8> = l.iter().copied().filter(|m| Some(*m) != self.last_mode).collect();
        let l = if opts.is_empty() { l.to_vec() } else { opts };
        let i = ((self.rand() * l.len() as f32) as usize).min(l.len() - 1);
        self.last_mode = Some(l[i]);
        l[i]
    }

    /// `startTransition`.
    pub fn start(&mut self, p: &mut Params, k: ThemeId, instant: bool, bpm: f32) {
        let from = p.theme_id();
        if k == from {
            return;
        }
        let beats = p.tr_dur;
        if instant || beats == 0 {
            self.active = false;
            p.apply_theme(k);
            return;
        }
        self.from_params = p.cur.clone();
        self.mode = self.pick_mode(p, from, k);
        self.from = from;
        self.p = 0.0;
        let bpm = if bpm > 0.0 { bpm } else { 126.0 };
        self.dur = (beats as f32 * 60.0 / bpm).clamp(0.25, 8.0);
        self.beats = beats as f32;
        self.start_beat = None;
        self.active = true;
        p.apply_theme(k);
    }

    /// Com Link: começa uma transição presa à grade de batidas da sessão.
    pub fn start_at_beat(&mut self, p: &mut Params, k: ThemeId, bpm: f32, beat: f64) {
        self.start(p, k, false, bpm);
        if self.active {
            self.start_beat = Some(beat);
        }
    }

    /// Com Link: chamado a cada batida inteira da sessão (`beat` = índice da batida).
    /// A transição pendente começa no tempo 1 do próximo compasso; a troca
    /// automática acontece nos múltiplos de 16/32/64 da grade (virada de frase).
    pub fn on_link_beat(&mut self, p: &mut Params, bpm: f32, xf_active: bool, beat: i64, quantum: i64) {
        if beat.rem_euclid(quantum.max(1)) == 0 {
            if let Some(k) = self.pending.take() {
                self.start_at_beat(p, k, bpm, beat as f64);
            }
        }
        self.last_link_beat = Some(beat);
        self.since_theme += 1;
        if p.tr_auto > 0 && (beat - self.phrase_offset).rem_euclid(p.tr_auto as i64) == 0 && !self.active && !xf_active && self.pending.is_none() {
            self.since_theme = 0;
            let next = self.pick_auto(p.theme_id());
            self.start_at_beat(p, next, bpm, beat as f64);
        }
    }

    /// Avança: pela batida do Link quando houver (e a transição tiver começado
    /// presa a ela), senão pelo tempo real.
    pub fn tick_link(&mut self, dt: f32, link_beat: Option<f64>) {
        match (self.active, self.start_beat, link_beat) {
            (true, Some(sb), Some(b)) => {
                self.p = ((b - sb) / self.beats.max(0.25) as f64) as f32;
                if self.p >= 1.0 || self.p < -0.5 {
                    self.active = false;
                }
                self.p = self.p.max(0.0);
            }
            _ => self.tick(dt),
        }
    }

    /// `setTheme`: com "começar no kick" ligado, espera o próximo kick.
    pub fn request(&mut self, p: &mut Params, k: ThemeId, instant: bool, bpm: f32) {
        self.active = false;
        if !instant && p.tr_kick && p.tr_dur > 0 {
            self.pending = Some(k);
            return;
        }
        self.pending = None;
        self.start(p, k, instant, bpm);
    }

    /// Parte de transições do `onBeat`. `xf_active`: crossfader misturando temas (fase 4).
    pub fn on_beat(&mut self, p: &mut Params, bpm: f32, xf_active: bool) {
        if let Some(k) = self.pending.take() {
            self.start(p, k, false, bpm);
        }
        self.since_theme += 1;
        if p.tr_auto > 0 && self.since_theme >= p.tr_auto && !self.active && !xf_active {
            self.since_theme = 0;
            let next = self.pick_auto(p.theme_id());
            self.start(p, next, false, bpm);
        }
    }

    /// Phrase Sync: o DJ aperta no tempo 1 da frase; a contagem da troca
    /// automática recomeça daqui (com Link, a grade passa a contar desta batida).
    pub fn phrase_sync(&mut self) {
        self.since_theme = 0;
        if let Some(b) = self.last_link_beat {
            self.phrase_offset = b;
        }
    }

    /// Tema da troca automática: sorteado no bloco (ou em todos), sem o atual
    /// nem os dois últimos que passaram.
    pub fn pick_auto(&mut self, cur: ThemeId) -> ThemeId {
        let all: Vec<ThemeId> = if self.pool.is_empty() { ORDER.to_vec() } else { self.pool.clone() };
        let mut opts: Vec<ThemeId> = all.iter().copied().filter(|t| *t != cur && !self.recent.contains(t)).collect();
        if opts.is_empty() {
            opts = all.iter().copied().filter(|t| *t != cur).collect();
        }
        if opts.is_empty() {
            return cur;
        }
        let i = ((self.rand() * opts.len() as f32) as usize).min(opts.len() - 1);
        self.recent.push(cur);
        let keep = (all.len().saturating_sub(2)).min(2);
        while self.recent.len() > keep {
            self.recent.remove(0);
        }
        opts[i]
    }

    /// Avança no tempo real (não no tempo dos visuais), como no web.
    pub fn tick(&mut self, dt: f32) {
        if self.active {
            self.p += dt / self.dur;
            if self.p >= 1.0 {
                self.active = false;
            }
        }
    }

    /// Progresso suavizado (smoothstep), o `uP` do shader.
    pub fn eased(&self) -> f32 {
        let x = self.p.clamp(0.0, 1.0);
        x * x * (3.0 - 2.0 * x)
    }

    /// Texto do `trInfo`.
    pub fn info(&self) -> String {
        if let Some(k) = self.pending {
            format!("Transição para {} no próximo kick…", k.def().name)
        } else if self.active {
            let (n, d) = TRN[self.mode as usize];
            format!("{n}: {d}")
        } else {
            "Troque de tema pelos botões ou pelas teclas 1–5. Shift + número corta seco.".into()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn troca_automatica_nao_repete() {
        let mut t = Transitions::default();
        let mut cur = ThemeId::Xerox;
        let mut hist = vec![cur];
        for _ in 0..60 {
            cur = t.pick_auto(cur);
            hist.push(cur);
        }
        for w in hist.windows(3) {
            assert!(w[0] != w[1] && w[0] != w[2] && w[1] != w[2], "{w:?}");
        }
        let mut m = Transitions::default();
        let p = Params::default();
        let mut last = 255;
        for _ in 0..30 {
            let k = m.pick_mode(&p, ThemeId::Xerox, ThemeId::Psy);
            assert_ne!(k, last);
            last = k;
        }
    }

    #[test]
    fn transicao_completa_em_batidas() {
        let mut p = Params::default();
        p.tr_kick = false;
        p.tr_dur = 4;
        let mut tr = Transitions::default();
        tr.request(&mut p, ThemeId::Simas, false, 120.0);
        assert!(tr.active);
        assert_eq!(p.theme_id(), ThemeId::Simas);
        assert_eq!(tr.from, ThemeId::Xerox);
        assert!([2u8, 0].contains(&tr.mode), "modo vindo de PAIRS");
        assert!((tr.dur - 2.0).abs() < 1e-6, "4 batidas a 120 BPM = 2 s");
        for _ in 0..119 {
            tr.tick(1.0 / 60.0);
        }
        assert!(tr.active);
        tr.tick(2.0 / 60.0);
        assert!(!tr.active);
    }

    #[test]
    fn espera_o_kick() {
        let mut p = Params::default();
        p.tr_kick = true;
        let mut tr = Transitions::default();
        tr.request(&mut p, ThemeId::Psy, false, 0.0);
        assert!(!tr.active);
        assert_eq!(p.theme_id(), ThemeId::Xerox);
        tr.on_beat(&mut p, 0.0, false);
        assert!(tr.active);
        assert_eq!(p.theme_id(), ThemeId::Psy);
        assert!((tr.dur - 2.0 * 60.0 / 126.0).abs() < 1e-5, "sem BPM usa 126");
    }

    #[test]
    fn corte_seco() {
        let mut p = Params::default();
        let mut tr = Transitions::default();
        tr.request(&mut p, ThemeId::Analog, true, 128.0);
        assert!(!tr.active && tr.pending.is_none());
        assert_eq!(p.theme_id(), ThemeId::Analog);
        p.tr_dur = 0;
        p.tr_kick = false;
        tr.request(&mut p, ThemeId::Simas, false, 128.0);
        assert!(!tr.active);
        assert_eq!(p.theme_id(), ThemeId::Simas);
    }

    #[test]
    fn link_comeca_no_compasso_e_termina_na_batida() {
        let mut p = Params::default();
        p.tr_kick = true;
        p.tr_dur = 4;
        let mut tr = Transitions::default();
        tr.request(&mut p, ThemeId::Psy, false, 128.0);
        for b in 9..=11 {
            tr.on_link_beat(&mut p, 128.0, false, b, 4);
            assert!(!tr.active, "não começa fora do tempo 1 (batida {b})");
        }
        tr.on_link_beat(&mut p, 128.0, false, 12, 4);
        assert!(tr.active && tr.start_beat == Some(12.0));
        tr.tick_link(0.016, Some(14.0));
        assert!((tr.p - 0.5).abs() < 1e-6, "metade em 2 de 4 batidas: {}", tr.p);
        tr.tick_link(0.016, Some(16.0));
        assert!(!tr.active, "termina exatamente na batida 16");
    }

    #[test]
    fn link_troca_automatica_na_virada_da_frase() {
        let mut p = Params::default();
        p.tr_auto = 32;
        let mut tr = Transitions::default();
        for b in 1..64 {
            tr.on_link_beat(&mut p, 128.0, false, b, 4);
            tr.tick_link(0.0, Some(b as f64 + 0.5));
            if b < 32 {
                assert_eq!(p.theme_id(), ThemeId::Xerox, "batida {b}");
            }
        }
        assert_ne!(p.theme_id(), ThemeId::Xerox, "trocou na batida 32");
        assert_eq!(tr.recent.len(), 1, "uma troca só");
    }

    #[test]
    fn modo_fixo_e_troca_automatica() {
        let mut p = Params::default();
        p.tr_mode = "6".into();
        p.tr_auto = 16;
        let mut tr = Transitions::default();
        for _ in 0..15 {
            tr.on_beat(&mut p, 128.0, false);
        }
        assert_eq!(p.theme_id(), ThemeId::Xerox);
        tr.on_beat(&mut p, 128.0, false);
        assert_ne!(p.theme_id(), ThemeId::Xerox);
        assert_eq!(tr.mode, 6);
    }
}
