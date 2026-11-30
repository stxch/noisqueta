//! Estado da controladora (`MS`, `DK`) e a lógica do módulo da FLX4 do web:
//! `onMidi`, `act`, `onPad` e `midiTick`.
//!
//! O que mexe em coisas de fora (tema, mídia, troca automática…) sai como
//! `Effect` numa fila pré-alocada que o app esvazia a cada quadro.

use crate::preset::{fmt_key, Preset, LOOPB, PADMODES, RATES};
use pulso_core::Signals;

const TAU: f32 = std::f32::consts::TAU;

/// Estado por deck (`DK`).
#[derive(Clone, Copy, Debug)]
pub struct Deck {
    pub fader: f32,
    pub trim: f32,
    pub hi: f32,
    pub mid: f32,
    pub low: f32,
    pub cfx: f32,
    pub tempo: f32,
    pub touch: bool,
    pub looping: bool,
    pub mode: u8,
}

impl Default for Deck {
    fn default() -> Self {
        Self { fader: 1.0, trim: 0.5, hi: 0.5, mid: 0.5, low: 0.5, cfx: 0.5, tempo: 0.5, touch: false, looping: false, mode: 0 }
    }
}

/// Beat FX visual (`MS.fx`).
#[derive(Clone, Copy, Debug)]
pub struct BeatFx {
    pub on: bool,
    pub kind: u8,
    pub level: f32,
    pub rate: usize,
    pub a: f32,
    pub ch: &'static str,
}

/// Efeitos globais (`MS`).
#[derive(Clone, Copy, Debug)]
pub struct Ms {
    pub filt: f32,
    pub tens: f32,
    pub int_s: f32,
    pub int: f32,
    pub boom: f32,
    pub hit: f32,
    pub rot: f32,
    pub spin: f32,
    pub spin_acc: f32,
    pub rad: f32,
    pub off_x: f32,
    pub hue_j: f32,
    pub hue_t: f32,
    pub hue_kick: f32,
    pub mir_x: bool,
    pub mir_y: bool,
    pub trail_b: f32,
    pub cue_t: f32,
    pub time_scale: f32,
    pub black: bool,
    pub black_s: f32,
    pub p1: u8,
    pub p1_t: f32,
    pub a1: f32,
    pub max_cut: f32,
    pub cut_at: f64,
    pub stut: bool,
    pub stut_idx: i32,
    pub stut_beats: f32,
    pub grain_b: f32,
    pub trim_c: f32,
    pub xf: f32,
    pub rate: f32,
    pub fx: BeatFx,
    /// Cor viva enquanto um efeito toca (saturação e tinta do tema, 0..1).
    pub vib: f32,
}

impl Default for Ms {
    fn default() -> Self {
        Self {
            filt: 0.0,
            tens: 0.0,
            int_s: 1.0,
            int: 1.0,
            boom: 0.0,
            hit: 0.0,
            rot: 0.0,
            spin: 0.0,
            spin_acc: 0.0,
            rad: 0.0,
            off_x: 0.0,
            hue_j: 0.0,
            hue_t: 0.0,
            hue_kick: 0.0,
            mir_x: false,
            mir_y: false,
            trail_b: 0.0,
            cue_t: 0.0,
            time_scale: 1.0,
            black: false,
            black_s: 0.0,
            p1: 0,
            p1_t: 0.0,
            a1: 0.0,
            max_cut: 0.0,
            cut_at: -10.0,
            stut: false,
            stut_idx: -1,
            stut_beats: 1.0,
            grain_b: 0.0,
            trim_c: 0.0,
            xf: 0.5,
            rate: 1.0,
            fx: BeatFx { on: false, kind: 0, level: 0.6, rate: 2, a: 0.0, ch: "1&2" },
            vib: 0.0,
        }
    }
}

/// Pedidos da controladora para o app.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Effect {
    /// Tema anterior/próximo (LOAD, BROWSE apertado). `instant` = corte seco.
    ThemeStep { step: i32, instant: bool },
    MediaStep(i32),
    MediaSelect(usize),
    /// SMART FADER: troca automática a cada 32 batidas liga/desliga.
    ToggleAutoTheme,
    /// SMART CFX: caleidoscópio liga/desliga.
    ToggleKal,
    /// Crossfader mexeu (o app decide se mistura temas).
    Crossfader(f32),
    /// Um controle foi aprendido (o app salva a config).
    Learned,
}

/// Última mensagem, para a linha de monitor (formatada só na interface).
#[derive(Clone, Copy, Debug, Default)]
pub enum LastMsg {
    #[default]
    None,
    Ctl { idx: usize, value: Option<u8> },
    Pad { deck: u8, mode: u8, idx: u8, shift: bool },
    Unknown((u8, u8)),
    Learned { idx: usize, key: (u8, u8) },
    FxSelect(u8),
    FxRate(usize),
    FxOn(bool),
}

pub struct Controller {
    pub preset: Preset,
    pub ms: Ms,
    pub dk: [Deck; 2],
    /// Pulso de batida vindo da controladora (play, hot cue, explosão do EQ).
    pub beat_boost: f32,
    /// Controle esperando o "Aprender".
    pub learning: Option<usize>,
    /// Momento (relógio interno) do último sinal de cada controle, para acender o diagrama.
    pub lit: Vec<f64>,
    pub last: LastMsg,
    pub effects: Vec<Effect>,
    pub clock: f64,
    pub msg_count: u64,
    /// Batida do Ableton Link, quando ativo (o app define antes do `tick`).
    pub link_beat: Option<f64>,
    /// Efeito sonoro de cada pad e do Beat FX (o app copia da config).
    pub fxmap: pulso_core::fxmap::FxMap,
    /// Pad FX segurado agora: efeito, pad, se está apertado e o envelope.
    pad_snd: pulso_core::fxmap::SoundFx,
    pad_idx: u8,
    pad_held: bool,
    pad_env: f32,
    /// Release FX armado (pad apertado, dispara ao soltar).
    pad_rel: bool,
    beat_env: f32,
    /// Relógio dos LFOs dos efeitos (flanger, phaser…).
    fx_t: f32,
    /// Knob de filtro dos canais (-1..1), para o Color FX.
    cfx_amt: f32,
}

impl Default for Controller {
    fn default() -> Self {
        Self::new()
    }
}

impl Controller {
    pub fn new() -> Self {
        let preset = Preset::flx4();
        let n = preset.ctls.len();
        Self {
            preset,
            ms: Ms::default(),
            dk: [Deck::default(); 2],
            beat_boost: 0.0,
            learning: None,
            lit: vec![-10.0; n],
            last: LastMsg::None,
            effects: Vec::with_capacity(64),
            clock: 0.0,
            msg_count: 0,
            link_beat: None,
            fxmap: Default::default(),
            pad_snd: Default::default(),
            pad_idx: 0,
            pad_held: false,
            pad_env: 0.0,
            pad_rel: false,
            beat_env: 0.0,
            fx_t: 0.0,
            cfx_amt: 0.0,
        }
    }

    fn light(&mut self, i: usize) {
        if let Some(l) = self.lit.get_mut(i) {
            *l = self.clock;
        }
    }

    /// Controle aceso (recebeu sinal nos últimos 220 ms).
    pub fn is_lit(&self, i: usize) -> bool {
        self.clock - self.lit.get(i).copied().unwrap_or(-10.0) < 0.22
    }

    fn emit(&mut self, e: Effect) {
        if self.effects.len() < 256 {
            self.effects.push(e);
        }
    }

    /// `onMidi` do web.
    pub fn on_midi(&mut self, data: [u8; 3]) {
        self.msg_count += 1;
        let [st, d1, d2] = data;
        let typ = st & 0xF0;
        if typ != 0x80 && typ != 0x90 && typ != 0xB0 {
            return;
        }
        let on = typ == 0x90 && d2 > 0;
        let off = typ == 0x80 || (typ == 0x90 && d2 == 0);
        let cc = typ == 0xB0;
        let s = if typ == 0x80 { 0x90 | (st & 15) } else { st };
        let key = (s, d1);
        if self.preset.is_skipped(key) {
            return;
        }
        if let Some(i) = self.learning {
            if on || cc {
                let id = self.preset.ctls[i].id.clone();
                self.preset.learn(&id, key);
                self.learning = None;
                self.last = LastMsg::Learned { idx: i, key };
                self.emit(Effect::Learned);
                return;
            }
        }
        if (0x97..=0x9A).contains(&s) {
            let deck = if s <= 0x98 { 0 } else { 1 };
            let shift = s == 0x98 || s == 0x9A;
            let mode = d1 >> 4;
            let idx = d1 & 7;
            if on || off {
                self.on_pad(deck, mode, idx, on, shift);
            }
            if on {
                if let Some(i) = self.preset.index(&format!("pad{deck}_{idx}")) {
                    self.light(i);
                }
                self.last = LastMsg::Pad { deck: deck as u8, mode, idx, shift };
            }
            return;
        }
        let Some((i, v)) = self.preset.lookup(key) else {
            if on || cc {
                self.last = LastMsg::Unknown(key);
            }
            return;
        };
        if on || cc {
            self.light(i);
            self.last = LastMsg::Ctl { idx: i, value: cc.then_some(d2) };
        }
        self.act(i, d2, on, off, cc, v);
    }

    /// `act` do web.
    fn act(&mut self, i: usize, d2: u8, on: bool, off: bool, cc: bool, v: &'static str) {
        let base = self.preset.ctls[i].base;
        let d = self.preset.ctls[i].deck.max(0) as usize;
        let val = d2 as f32 / 127.0;
        let ms = &mut self.ms;
        match base {
            "play" if on => {
                ms.hit = 1.0;
                self.beat_boost = 1.0;
            }
            "cue" if on => ms.cue_t = 0.45,
            "sync" if on => {
                ms.rot = 0.0;
                ms.spin = 0.0;
                ms.hue_t = 0.0;
                ms.mir_x = false;
                ms.mir_y = false;
                ms.hit = 0.5;
            }
            "loopIn" | "loopOut" if on => self.dk[d].looping = true,
            "exit" if on => self.dk[d].looping = !self.dk[d].looping,
            "callL" if on => self.emit(Effect::MediaStep(-1)),
            "callR" if on => self.emit(Effect::MediaStep(1)),
            "tempo" => self.dk[d].tempo = val,
            "jog" => {
                if cc && !self.fxmap.jog {
                    // jog só no som (opção no painel)
                } else if !cc {
                    if on || off {
                        self.dk[d].touch = on;
                    }
                } else {
                    let delta = d2 as f32 - 64.0;
                    match v {
                        "lateral" => ms.off_x += delta * 0.0018,
                        "shift" => ms.rot += delta * 0.03,
                        _ => {
                            ms.spin_acc += delta;
                            if self.dk[d].touch {
                                ms.rot += delta * 0.012;
                            }
                        }
                    }
                }
            }
            "modeHot" if on => self.dk[d].mode = if v.is_empty() { 0 } else { 4 },
            "modeFx" if on => self.dk[d].mode = if v.is_empty() { 1 } else { 5 },
            "modeJump" if on => self.dk[d].mode = if v.is_empty() { 2 } else { 6 },
            "modeSamp" if on => self.dk[d].mode = if v.is_empty() { 3 } else { 7 },
            "trim" => self.dk[d].trim = val,
            "hi" => self.dk[d].hi = val,
            "mid" => self.dk[d].mid = val,
            "low" => self.dk[d].low = val,
            "fader" => self.dk[d].fader = val,
            "cfx" => self.dk[d].cfx = val,
            "pfl" if on => {
                if d == 1 {
                    ms.mir_y = !ms.mir_y;
                } else {
                    ms.mir_x = !ms.mir_x;
                }
            }
            // LOAD não mexe no visual: só o MIC LEVEL troca o efeito (e o tema fica no painel)
            "load" => {}
            "xf" => {
                ms.xf = val;
                self.emit(Effect::Crossfader(val));
            }
            "browse" => {
                if cc {
                    if d2 != 64 {
                        self.emit(Effect::MediaStep(if d2 < 64 { 1 } else { -1 }));
                    }
                }
            }
            "headMix" => ms.grain_b = val,
            // o FX SELECT não troca o efeito visual (fica no painel ou no MIC LEVEL)
            "fxSel" if on => {}
            "micLevel" => {
                let n = self.fxmap.beat.len().max(1);
                let i = ((val * (n - 1) as f32).round() as usize).min(n - 1);
                if i != self.fxmap.beat_cur {
                    self.fxmap.beat_cur = i;
                    self.last = LastMsg::FxSelect(i as u8);
                }
            }
            "beatL" if on => {
                ms.fx.rate = (ms.fx.rate + 1).min(4);
                self.last = LastMsg::FxRate(ms.fx.rate);
            }
            "beatR" if on => {
                ms.fx.rate = ms.fx.rate.saturating_sub(1);
                self.last = LastMsg::FxRate(ms.fx.rate);
            }
            "fxCh" if on => ms.fx.ch = v,
            "fxLevel" => ms.fx.level = val,
            "fxOn" if on => {
                ms.fx.on = !ms.fx.on;
                self.last = LastMsg::FxOn(ms.fx.on);
            }
            "masterCue" if on => ms.black = !ms.black,
            "smartFader" if on => self.emit(Effect::ToggleAutoTheme),
            "smartCfx" if on => self.emit(Effect::ToggleKal),
            _ => {}
        }
    }

    /// `onPad` do web.
    fn on_pad(&mut self, deck: usize, mode: u8, idx: u8, on: bool, shift: bool) {
        self.dk[deck].mode = mode;
        let ms = &mut self.ms;
        match mode {
            0 if on => {
                if shift {
                    ms.hue_t = 0.0;
                } else {
                    ms.hit = 0.8;
                    self.beat_boost = 1.0;
                    ms.hue_kick = (idx as f32 + 1.0) / 8.0;
                }
            }
            // Pad FX: o efeito que o DJ pôs neste pad no Rekordbox
            1 | 5 => {
                let bank = if mode == 5 { &self.fxmap.pad2 } else { &self.fxmap.pad1 };
                if on {
                    self.pad_snd = bank.get(idx as usize).copied().unwrap_or_default();
                    self.pad_idx = idx;
                    self.pad_held = true;
                } else if self.pad_idx == idx {
                    self.pad_held = false;
                }
            }
            2 if on => ms.off_x += if idx % 2 == 1 { 1.0 } else { -1.0 } * (0.06 + 0.05 * (idx >> 1) as f32),
            3 if on => {
                ms.hit = 0.6;
                self.emit(Effect::MediaSelect(idx as usize));
            }
            4 | 7 if on => ms.hue_t = if shift { 0.0 } else { idx as f32 / 8.0 },
            6 if on => {
                if ms.stut && ms.stut_idx == idx as i32 {
                    ms.stut = false;
                    ms.stut_idx = -1;
                } else {
                    ms.stut = true;
                    ms.stut_idx = idx as i32;
                    ms.stut_beats = LOOPB[idx as usize];
                }
            }
            _ => {}
        }
    }

    /// `midiTick` do web. Ajusta os sinais (EQ) e avança os efeitos.
    /// `vis_t`: tempo dos visuais (para o stutter); `bpm`: 0 = desconhecido.
    pub fn tick(&mut self, dt: f32, bpm: f32, vis_t: f32, sig: &mut Signals) {
        self.clock += dt as f64;
        let now = self.clock;
        let ms = &mut self.ms;
        let [d0, d1] = self.dk;
        let w0 = d0.fader * ((1.0 - ms.xf) * 2.0).min(1.0);
        let w1 = d1.fader * (ms.xf * 2.0).min(1.0);
        let w = w0 + w1;
        let avg = |f: fn(&Deck) -> f32| if w > 0.001 { (f(&d0) * w0 + f(&d1) * w1) / w } else { 0.5 };
        let f = avg(|d| d.cfx) * 2.0 - 1.0;
        let f = if f.abs() < 0.06 { 0.0 } else { f };
        self.cfx_amt = f;
        // o filtro clássico só quando o Color FX escolhido é Filter
        let filt_t = if self.fxmap.color == pulso_core::fxmap::ColorFx::Filter { f } else { 0.0 };
        let k = 1.0 - (-dt / 0.08).exp();
        ms.filt += (filt_t - ms.filt) * k;
        // EQ de grave: cortar segura a tensão; soltar rápido explode
        let cut = ((0.5 - avg(|d| d.low)) / 0.45).clamp(0.0, 1.0);
        if cut > 0.55 {
            ms.max_cut = ms.max_cut.max(cut);
            ms.cut_at = now;
        }
        if cut < 0.15 && ms.max_cut > 0.55 && now - ms.cut_at < 1.5 {
            ms.boom = 1.0;
            self.beat_boost = 1.0;
            ms.max_cut = 0.0;
        }
        if cut < 0.15 {
            ms.max_cut = 0.0;
        }
        ms.tens += (cut - ms.tens) * (1.0 - (-dt / 0.25).exp());
        let em = |x: f32| if x < 0.5 { x / 0.5 } else { 1.0 + (x - 0.5) * 1.6 };
        sig.bass *= em(avg(|d| d.low));
        sig.mid *= em(avg(|d| d.mid));
        sig.high *= em(avg(|d| d.hi));
        ms.trim_c = (avg(|d| d.trim) - 0.5) * 1.2;
        ms.time_scale = 1.0 + (avg(|d| d.tempo) - 0.5) * 0.8;
        let bps = if bpm > 0.0 { bpm } else { 126.0 } / 60.0;
        let mut stut_mul = 1.0;
        if ms.stut {
            // o web deixava até 12 Hz; aqui fica em 8 Hz (limite de fotossensibilidade)
            let fq = bps / ms.stut_beats;
            let x = match self.link_beat {
                // com Link: preso à batida da sessão (só se couber nos 8 Hz)
                Some(b) if fq <= 8.0 => (b / ms.stut_beats as f64) as f32,
                _ => vis_t * fq.min(8.0),
            };
            stut_mul = 0.35 + 0.65 * if (x * TAU).sin() > 0.0 { 1.0 } else { 0.0 };
        }
        ms.int_s += ((0.08 + 0.92 * w0.max(w1).min(1.0)) - ms.int_s) * k;
        ms.int = ms.int_s * stut_mul;
        let loop_on = (d0.looping && w0 > 0.05) || (d1.looping && w1 > 0.05);
        ms.cue_t = (ms.cue_t - dt).max(0.0);
        ms.trail_b = if ms.cue_t > 0.0 {
            0.97
        } else if ms.stut {
            0.7
        } else if loop_on {
            0.5
        } else {
            0.0
        };
        ms.hit *= (-dt / 0.1).exp();
        ms.boom *= (-dt / 0.35).exp();
        ms.a1 += (ms.p1_t - ms.a1) * (1.0 - (-dt / 0.04).exp());
        let fx_t = if ms.fx.on { 0.3 + ms.fx.level * 0.9 } else { 0.0 };
        ms.fx.a += (fx_t - ms.fx.a) * (1.0 - (-dt / 0.06).exp());
        // strobo do Beat FX: no máximo 8 Hz
        ms.rate = (bps / RATES[ms.fx.rate]).clamp(0.25, 8.0);
        ms.hue_kick *= (-dt / 0.5).exp();
        ms.hue_j += (ms.hue_t + ms.hue_kick - ms.hue_j) * (1.0 - (-dt / 0.12).exp());
        ms.off_x *= (-dt / 0.25).exp();
        // jog: velocidade instantânea, backspin com inércia, volta ao zero quando solta
        let inst = ms.spin_acc * 0.004 / dt.max(0.001);
        ms.spin_acc = 0.0;
        ms.spin += (inst - ms.spin) * if inst != 0.0 { 0.5 } else { 1.0 - (-dt / 0.7).exp() };
        ms.rot += ms.spin * dt;
        if ms.spin.abs() < 0.4 && !d0.touch && !d1.touch {
            ms.rot -= TAU * (ms.rot / TAU).round();
            ms.rot *= (-dt / 0.3).exp();
        }
        ms.rad = (ms.spin.abs() / 6.0).min(1.2);
        let bt = if ms.black { 1.0 } else { 0.0 };
        ms.black_s += (bt - ms.black_s) * (1.0 - (-dt / 0.15).exp());
        self.beat_boost *= (-dt / 0.12).exp();
        sig.beat = sig.beat.max(self.beat_boost);
        self.sound_fx(dt, bps);
    }

    /// Pad FX e Beat FX: o visual de cada efeito imita o som, com ataque
    /// rápido e a cauda do próprio efeito (eco e reverb somem devagar).
    fn sound_fx(&mut self, dt: f32, bps: f32) {
        use pulso_core::fxmap::SoundFx;
        self.fx_t += dt;
        let k = self.fxmap.strength.clamp(0.0, 1.5);
        // pad: ataque de 30 ms; ao soltar, a cauda do efeito
        let tail = self.pad_snd.tail();
        if self.pad_snd.is_release() {
            // Release FX: nada enquanto segura; ao soltar, dispara inteiro e decai
            if self.pad_held {
                self.pad_env = 0.0;
                self.pad_rel = true;
            } else if self.pad_rel {
                self.pad_rel = false;
                self.pad_env = 1.0;
            } else {
                self.pad_env *= (-dt / tail).exp();
            }
        } else {
            let target = if self.pad_held { 1.0 } else { 0.0 };
            let tau = if self.pad_held { 0.03 } else { tail };
            self.pad_env += (target - self.pad_env) * (1.0 - (-dt / tau).exp());
        }
        let beat_fx = self.fxmap.beat.get(self.fxmap.beat_cur).copied().unwrap_or_default();
        let bt = if self.ms.fx.on { 0.35 + 0.65 * self.ms.fx.level } else { 0.0 };
        let btau = if self.ms.fx.on { 0.04 } else { beat_fx.tail() };
        self.beat_env += (bt - self.beat_env) * (1.0 - (-dt / btau).exp());
        // fase no tempo: Beat FX na subdivisão escolhida; pad em 1/2 batida
        let beat_pos = match self.link_beat {
            Some(b) => b as f32,
            None => self.clock as f32 * bps,
        };
        let beat_rate = RATES[self.ms.fx.rate];
        // o Beat FX não usa mais os efeitos fixos do passe final
        self.ms.fx.a = 0.0;
        self.ms.p1_t = 0.0;
        let (pad, pa) = (self.pad_snd, self.pad_env * k);
        let (bfx, ba) = (beat_fx, self.beat_env * k);
        let t = self.fx_t;
        self.ms.vib = 0.0;
        // Color FX no knob de filtro (Filter já foi aplicado como filtro clássico)
        let cf = self.fxmap.color;
        let ca = self.cfx_amt.abs() * k;
        if cf != pulso_core::fxmap::ColorFx::Filter && ca > 0.02 {
            if cf == pulso_core::fxmap::ColorFx::Pitch {
                // pitch de dois lados: esquerda freia, direita acelera
                self.ms.time_scale *= (1.0 + 0.7 * self.cfx_amt).max(0.2);
                self.ms.vib = self.ms.vib.max(0.3 * ca);
            } else {
                apply_fx(&mut self.ms, cf.as_sound(), ca, beat_pos / 0.5, t, dt);
            }
        }
        if pa > 0.01 {
            apply_fx(&mut self.ms, pad, pa, beat_pos / 0.5, t, dt);
        }
        if ba > 0.01 {
            apply_fx(&mut self.ms, bfx, ba, beat_pos / beat_rate, t, dt);
        }
        let _ = SoundFx::Nenhum;
    }

    /// Texto da linha de monitor (`midiMon`), montado só quando a interface pede.
    pub fn monitor_text(&self) -> String {
        match self.last {
            LastMsg::None => String::new(),
            LastMsg::Ctl { idx, value } => {
                let c = &self.preset.ctls[idx];
                match value {
                    Some(v) => format!("{} = {v}", c.name),
                    None => c.name.clone(),
                }
            }
            LastMsg::Pad { deck, mode, idx, shift } => format!(
                "PAD {} deck {} · {}{}",
                idx + 1,
                deck + 1,
                PADMODES.get(mode as usize).copied().unwrap_or("modo ?"),
                if shift { " + SHIFT" } else { "" }
            ),
            LastMsg::Unknown(k) => format!("Sinal fora do preset: {}", fmt_key(k)),
            LastMsg::Learned { idx, key } => format!("{} aprendido: {}", self.preset.ctls[idx].name, fmt_key(key)),
            LastMsg::FxSelect(k) => format!("Beat FX: {}", self.fxmap.beat.get(k as usize).map(|f| f.label()).unwrap_or("?")),
            LastMsg::FxRate(r) => format!("Ritmo do FX: {} batida(s)", RATES[r]),
            LastMsg::FxOn(on) => {
                if on {
                    format!("Beat FX ligado: {}", self.fxmap.beat.get(self.fxmap.beat_cur).map(|f| f.label()).unwrap_or("?"))
                } else {
                    "Beat FX visual desligado".into()
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(c: &mut Controller, frames: usize) -> Signals {
        let mut s = Signals { bass: 0.5, mid: 0.5, high: 0.5, ..Default::default() };
        for _ in 0..frames {
            s = Signals { bass: 0.5, mid: 0.5, high: 0.5, ..Default::default() };
            c.tick(1.0 / 60.0, 126.0, 0.0, &mut s);
        }
        s
    }

    #[test]
    fn preset_tem_os_74_controles_do_web() {
        let p = Preset::flx4();
        assert_eq!(p.ctls.len(), 75); // 31 por deck + 12 globais do web + MIC LEVEL
        assert!(p.index("pad1_7").is_some() && p.index("smartCfx").is_some());
        assert_eq!(p.lookup((0x90, 0x0B)).map(|x| p.ctls[x.0].id.as_str()), Some("play0"));
        assert_eq!(p.lookup((0xB1, 0x0F)).map(|x| p.ctls[x.0].id.as_str()), Some("low1"));
        assert_eq!(p.lookup((0xB6, 0x18)).map(|x| p.ctls[x.0].id.as_str()), Some("cfx1"));
        assert!(p.is_skipped((176, 32)));
    }

    #[test]
    fn sem_controladora_tudo_neutro() {
        let mut c = Controller::new();
        let s = run(&mut c, 120);
        assert_eq!((s.bass, s.mid, s.high), (0.5, 0.5, 0.5));
        assert!((c.ms.int - 1.0).abs() < 1e-4 && c.ms.filt == 0.0 && c.ms.tens == 0.0 && c.ms.time_scale == 1.0);
    }

    #[test]
    fn eq_de_grave_corta_e_explode() {
        let mut c = Controller::new();
        c.on_midi([0xB6, 0x1F, 0]); // crossfader todo no deck 1
        c.on_midi([0xB0, 0x0F, 0]); // LOW do deck 1 no mínimo
        run(&mut c, 60);
        assert!(c.ms.tens > 0.9, "tensão {}", c.ms.tens);
        c.on_midi([0xB0, 0x0F, 64]); // solta
        let mut s = Signals::default();
        c.tick(1.0 / 60.0, 126.0, 0.0, &mut s);
        assert!(c.ms.boom > 0.8 && s.beat > 0.8, "explosão {} batida {}", c.ms.boom, s.beat);
    }

    #[test]
    fn eq_alto_realca_banda() {
        let mut c = Controller::new();
        c.on_midi([0xB6, 0x1F, 0]); // crossfader todo no deck 1
        c.on_midi([0xB0, 0x07, 127]); // HI no máximo
        let s = run(&mut c, 1);
        assert!(s.high > 0.5 * 1.7, "agudo {}", s.high);
    }

    #[test]
    fn jog_gira_e_volta() {
        let mut c = Controller::new();
        c.fxmap.jog = true;
        for _ in 0..10 {
            c.on_midi([0xB0, 0x22, 64 + 20]);
            run(&mut c, 1);
        }
        assert!(c.ms.spin > 1.0 && c.ms.rot > 0.0, "spin {} rot {}", c.ms.spin, c.ms.rot);
        run(&mut c, 300);
        assert!(c.ms.rot.abs() < 0.05 && c.ms.spin.abs() < 0.1, "voltou ao zero: rot {}", c.ms.rot);
    }

    #[test]
    fn pads_e_beat_fx() {
        let mut c = Controller::new();
        // pad FX 1, pad 7 = Flanger no mapa padrão: separação RGB que vai e volta
        c.on_midi([0x97, 0x10 | 6, 127]);
        run(&mut c, 10);
        assert_eq!(c.ms.p1, 4);
        assert!(c.ms.a1 > 0.1, "flanger a1 {}", c.ms.a1);
        c.on_midi([0x87, 0x10 | 6, 0]); // solta (note off)
        run(&mut c, 60);
        assert!(c.ms.a1 < 0.05, "sumiu depois da cauda: {}", c.ms.a1);
        // pad 1 = Echo: rastro, com cauda longa depois de soltar
        c.on_midi([0x97, 0x10, 127]);
        run(&mut c, 10);
        assert!(c.ms.trail_b > 0.6, "echo trail {}", c.ms.trail_b);
        c.on_midi([0x87, 0x10, 0]);
        run(&mut c, 6);
        assert!(c.ms.trail_b > 0.5, "cauda do echo {}", c.ms.trail_b);
        let antes = c.fxmap.beat_cur;
        c.on_midi([0x94, 0x63, 127]); // FX SELECT não troca o efeito visual
        assert_eq!(c.fxmap.beat_cur, antes);
        c.fxmap.beat_cur = 1; // Echo (escolhido no painel)
        c.on_midi([0x94, 0x47, 127]); // FX ON
        run(&mut c, 30);
        assert_eq!(c.fxmap.beat[c.fxmap.beat_cur], pulso_core::fxmap::SoundFx::Echo);
        assert!(c.ms.fx.on && c.ms.trail_b > 0.6);
        c.on_midi([0x99, 0x30 | 2, 127]); // deck 2, sampler, pad 3
        assert!(c.effects.contains(&Effect::MediaSelect(2)));
    }

    #[test]
    fn strobo_e_stutter_ate_8_hz() {
        let mut c = Controller::new();
        c.ms.fx.rate = 0; // 0,25 batida
        run(&mut c, 1);
        assert!(c.ms.rate <= 8.0, "strobo {} Hz", c.ms.rate);
        c.on_midi([0x97, 0x60, 127]); // beat loop 1/4
        let mut s = Signals::default();
        // conta trocas do stutter em 1 s de tempo visual a 200 BPM
        let mut flips = 0;
        let mut prev = 1.0;
        for i in 0..1000 {
            c.tick(0.001, 200.0, i as f32 / 1000.0, &mut s);
            let lvl = if c.ms.int < 0.6 { 0.0 } else { 1.0 };
            if lvl != prev {
                flips += 1;
            }
            prev = lvl;
        }
        assert!(flips <= 17, "stutter trocou {flips} vezes em 1 s");
    }

    #[test]
    fn aprender_e_skip() {
        let mut c = Controller::new();
        let i = c.preset.index("masterCue").unwrap();
        c.learning = Some(i);
        c.on_midi([176, 32, 10]); // LSB ignorada, não aprende
        assert_eq!(c.learning, Some(i));
        c.on_midi([0x96, 0x63, 127]);
        assert_eq!(c.preset.learned.get("masterCue"), Some(&(0x96, 0x63)));
        c.on_midi([0x96, 0x63, 127]);
        assert!(c.ms.black);
        assert_eq!(c.preset.learned_json()["masterCue"], "150:99");
    }

    #[test]
    fn crossfader_pesa_os_decks() {
        let mut c = Controller::new();
        c.on_midi([0xB0, 0x0F, 0]); // corta o grave só do deck 1
        c.on_midi([0xB6, 0x1F, 127]); // crossfader todo no deck 2
        let s = run(&mut c, 30);
        assert!((s.bass - 0.5).abs() < 1e-4, "deck 1 fora do ar não deveria cortar o grave");
        assert!(c.effects.contains(&Effect::Crossfader(1.0)));
    }
}

/// Soma o visual de um efeito sonoro aos efeitos globais. `a` 0..1 (envelope ×
/// força), `ph` = posição em subdivisões (inteiro = uma repetição do efeito),
/// `t` = relógio dos LFOs. O efeito acompanha o som sem destruir a imagem: o
/// grosso é rastro, movimento e cor viva (`vib`), não deformação.
fn apply_fx(ms: &mut Ms, fx: pulso_core::fxmap::SoundFx, a: f32, ph: f32, t: f32, dt: f32) {
    use pulso_core::fxmap::SoundFx::*;
    use std::f32::consts::TAU;
    let a = a.min(1.5);
    let a1 = a.min(1.0);
    // porta no ritmo, nunca acima de 8 Hz (o limitador de flash segue valendo)
    let gate = |ph: f32| if ph.fract() < 0.5 { 1.0 } else { 0.0 };
    let side = |ph: f32| if (ph.floor() as i64).rem_euclid(2) == 0 { 1.0 } else { -1.0 };
    let trail = |ms: &mut Ms, v: f32| ms.trail_b = ms.trail_b.max(v.min(0.9));
    let vib = |ms: &mut Ms, v: f32| ms.vib = ms.vib.max(v.min(1.0));
    match fx {
        Nenhum => {}
        Echo => {
            trail(ms, 0.45 + 0.3 * a1);
            vib(ms, 0.45 * a1);
        }
        Delay => {
            trail(ms, 0.4 + 0.3 * a1);
            ms.off_x += 0.01 * a1 * gate(ph);
            vib(ms, 0.4 * a1);
        }
        PingPong | Pan => {
            if fx == PingPong {
                trail(ms, 0.4 + 0.3 * a1);
            }
            let s = if fx == Pan { (ph * TAU * 0.5).sin() } else { side(ph) };
            ms.off_x = 0.025 * a1 * s;
            vib(ms, 0.35 * a1);
        }
        // reverb: espaço, não borrão — rastro moderado, brilho e cor que
        // deriva devagar; é o efeito mais usado no knob, então é o mais bonito
        Reverb => {
            trail(ms, 0.5 + 0.25 * a1);
            ms.rad = ms.rad.max(0.1 * a1);
            vib(ms, 0.35 + 0.55 * a1);
            ms.hue_j += 0.05 * a1 * (t * 0.35).sin();
        }
        Spiral => {
            trail(ms, 0.5 + 0.3 * a1);
            ms.rot += 0.7 * a1 * dt;
            vib(ms, 0.5 * a1);
        }
        Trans => {
            ms.int *= 1.0 - 0.6 * a1 * (1.0 - gate(ph));
            vib(ms, 0.3 * a1);
        }
        Flanger | EnigmaJet => {
            let sp = if fx == EnigmaJet { 0.9 } else { 0.5 };
            let l = 0.5 + 0.5 * (t * TAU * sp).sin();
            ms.p1 = 4; // separação RGB
            ms.a1 = ms.a1.max((if fx == EnigmaJet { 0.6 } else { 0.4 }) * a1 * l);
            ms.hue_j += (if fx == EnigmaJet { 0.15 } else { 0.07 }) * a1 * (l - 0.5);
            vib(ms, 0.6 * a1);
        }
        Phaser => {
            let s = (t * TAU * 0.35).sin();
            ms.off_x += 0.006 * a1 * s;
            ms.hue_j += 0.05 * a1 * s;
            vib(ms, 0.5 * a1);
        }
        Filter => ms.filt = ms.filt.min(-0.7 * a1),
        Pitch => {
            ms.time_scale *= 1.0 + 0.7 * a1;
            vib(ms, 0.3 * a1);
        }
        Roll | SlipRoll | RevRoll => {
            ms.int *= 1.0 - 0.35 * a1 * (1.0 - gate(ph));
            trail(ms, 0.5 * a1);
            if fx == RevRoll {
                ms.rot -= 0.5 * a1 * dt;
            }
            vib(ms, 0.35 * a1);
        }
        RelEcho => {
            trail(ms, 0.6 + 0.3 * a1);
            vib(ms, 0.5 * a1);
        }
        RelBackspin => {
            trail(ms, 0.4 * a1);
            ms.rot -= 6.0 * a1 * dt;
            ms.time_scale *= 1.0 - 1.6 * a1;
        }
        RelVinylBrake => {
            ms.time_scale *= (1.0 - a1).max(0.0);
            ms.int *= 1.0 - 0.6 * a1;
        }
        VinylBrake => {
            ms.time_scale *= (1.0 - 0.95 * a1).max(0.0);
            ms.int *= 1.0 - 0.4 * a1;
        }
        Helix | MobiusSaw | MobiusTri => {
            let ramp = match fx {
                MobiusTri => 1.0 - (2.0 * (t * 0.25).fract() - 1.0).abs(),
                _ => (t * 0.25).fract(),
            };
            ms.hue_j += 0.25 * a1 * ramp;
            if fx == Helix {
                ms.rot += 0.5 * a1 * dt;
            }
            vib(ms, 0.7 * a1);
        }
        Noise => ms.grain_b = ms.grain_b.max(0.7 * a1),
        Crush | Robot => {
            ms.p1 = 5; // mosaico
            ms.a1 = ms.a1.max(if fx == Robot { 0.2 } else { 0.4 } * a1);
            if fx == Robot {
                ms.hue_j += 0.1 * a1;
            }
        }
        RevDelay => {
            trail(ms, 0.45 + 0.3 * a1);
            ms.rot -= 0.25 * a1 * dt;
            vib(ms, 0.45 * a1);
        }
        MtDelay => {
            trail(ms, 0.45 + 0.3 * a1);
            ms.off_x += 0.008 * a1 * ((ph.fract() * 4.0).floor() - 1.5) / 1.5;
            vib(ms, 0.45 * a1);
        }
        UpEcho | DownEcho => {
            trail(ms, 0.45 + 0.3 * a1);
            let up = if fx == UpEcho { 1.0 } else { -1.0 };
            ms.hue_j += 0.08 * a1 * up * (ph.fract());
            if fx == DownEcho {
                ms.int *= 1.0 - 0.25 * a1;
            }
            vib(ms, 0.5 * a1);
        }
        LowCutEcho => {
            trail(ms, 0.45 + 0.3 * a1);
            ms.filt = ms.filt.max(0.35 * a1); // contornos, sem o peso
            vib(ms, 0.4 * a1);
        }
    }
}