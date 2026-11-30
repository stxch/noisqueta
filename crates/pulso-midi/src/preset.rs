//! Preset embutido da DDJ-FLX4 (tabelas `CT`, `LUT` e `SKIP` do index.html).
//!
//! Mensagens conferidas com o mapeamento da FLX4 no Mixxx:
//! deck 1 = notas 0x90 / CC 0xB0, deck 2 = 0x91 / 0xB1; pads 0x97/0x99
//! (+SHIFT 0x98/0x9A); mixer 0xB6; browser 0x96; Beat FX 0x94/0x95 e CC 0xB4.
//! Os ids dos controles são os mesmos do web, para o `pulso-ddj-flx4.json`
//! exportado lá continuar valendo aqui.

use std::collections::{HashMap, HashSet};

pub const FXN: [&str; 8] = ["Strobo", "Inverter", "Caleidoscópio", "Espelho", "RGB", "Mosaico", "Zoom borrado", "Corte P&B"];
pub const RATES: [f32; 5] = [0.25, 0.5, 1.0, 2.0, 4.0];
pub const PADMODES: [&str; 8] = ["Hot cue", "Pad FX 1", "Beat jump", "Sampler", "Keyboard", "Pad FX 2", "Beat loop", "Key shift"];
pub const LOOPB: [f32; 8] = [0.25, 0.5, 1.0, 2.0, 4.0, 8.0, 16.0, 32.0];

/// Forma do controle no diagrama (espaço 1000 × 520, como o SVG do web).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Rect { x: f32, y: f32, w: f32, h: f32 },
    Circle { x: f32, y: f32, r: f32 },
}

#[derive(Clone, Debug)]
pub struct Ctl {
    pub id: String,
    /// Tipo do controle (`base` do web): "play", "jog", "pad"…
    pub base: &'static str,
    pub name: String,
    /// 0, 1 ou -1 (global).
    pub deck: i8,
    /// (status, data1, variante) — variante vazia = mensagem principal.
    pub msgs: Vec<(u8, u8, &'static str)>,
    pub fx: String,
    pub shape: Shape,
    pub label: String,
}

impl Ctl {
    /// Controles cuja mensagem não está no mapeamento de referência: o usuário aprende.
    pub fn learnable(&self) -> bool {
        self.msgs.is_empty() && self.base != "pad"
    }
}

pub struct Preset {
    pub ctls: Vec<Ctl>,
    /// (status, data1) -> (índice do controle, variante)
    lut: HashMap<(u8, u8), (usize, &'static str)>,
    skip: HashSet<(u8, u8)>,
    idx: HashMap<String, usize>,
    /// id -> chave aprendida (status, data1)
    pub learned: HashMap<String, (u8, u8)>,
}

/// "150:99" -> (150, 99), formato do web.
pub fn parse_key(s: &str) -> Option<(u8, u8)> {
    let (a, b) = s.split_once(':')?;
    Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
}

pub fn key_string(k: (u8, u8)) -> String {
    format!("{}:{}", k.0, k.1)
}

/// `fmtKey` do web: "CC 15 (0xB0 0x0F)" ou "Nota 11 (0x90 0x0B)".
pub fn fmt_key(k: (u8, u8)) -> String {
    format!("{} {} (0x{:02X} 0x{:02X})", if k.0 >= 0xB0 { "CC" } else { "Nota" }, k.1, k.0, k.1)
}

impl Preset {
    pub fn flx4() -> Self {
        let mut p = Preset { ctls: Vec::with_capacity(80), lut: HashMap::new(), skip: HashSet::new(), idx: HashMap::new(), learned: HashMap::new() };
        // LSBs de 14 bits (ignoradas)
        for k in [
            (176, 32), (176, 36), (176, 39), (176, 43), (176, 47), (176, 51),
            (177, 32), (177, 36), (177, 39), (177, 43), (177, 47), (177, 51),
            (182, 55), (182, 56), (182, 63), (182, 44), (180, 34),
        ] {
            p.skip.insert(k);
        }

        for d in 0u8..2 {
            let n_ = 0x90 + d;
            let k_ = 0xB0 + d;
            let sfx = format!(" {}", d + 1);
            let rx = |x: f32, w: f32| if d == 1 { 1000.0 - x - w } else { x };
            let cx = |x: f32| if d == 1 { 1000.0 - x } else { x };
            let r = |x: f32, y: f32, w: f32, h: f32| Shape::Rect { x: rx(x, w), y, w, h };
            let o = |x: f32, y: f32, rad: f32| Shape::Circle { x: cx(x), y, r: rad };
            let dk = d as i8;
            let id = |b: &str| format!("{b}{d}");
            p.c(id("play"), "play", format!("PLAY/PAUSE{sfx}"), dk, vec![(n_, 0x0B, "")], "Flash e soco de zoom ao dar play.", o(62.0, 452.0, 22.0), "PLAY");
            p.c(id("cue"), "cue", format!("CUE{sfx}"), dk, vec![(n_, 0x0C, "")], "Congela a imagem por um instante (rastro máximo).", o(62.0, 398.0, 22.0), "CUE");
            p.c(id("shift"), "shift", format!("SHIFT{sfx}"), dk, vec![(n_, 0x3F, "")], "Modificador. SHIFT + pads, loop e botões já são reconhecidos.", r(32.0, 334.0, 60.0, 24.0), "SHIFT");
            p.c(id("sync"), "sync", format!("BEAT SYNC{sfx}"), dk, vec![(n_, 0x58, ""), (n_, 0x5C, "segurar"), (n_, 0x60, "shift")], "Reseta rotação, cor e espelhos e dá um flash leve.", r(318.0, 80.0, 62.0, 24.0), "SYNC");
            p.c(id("in"), "loopIn", format!("LOOP IN{sfx}"), dk, vec![(n_, 0x10, ""), (n_, 0x4C, "shift")], "Liga o eco de loop: a imagem fica presa num rastro.", r(36.0, 80.0, 52.0, 24.0), "IN");
            p.c(id("out"), "loopOut", format!("LOOP OUT{sfx}"), dk, vec![(n_, 0x11, ""), (n_, 0x4E, "shift")], "Fecha o loop e mantém o eco ligado.", r(94.0, 80.0, 52.0, 24.0), "OUT");
            p.c(id("exit"), "exit", format!("4BEAT/EXIT{sfx}"), dk, vec![(n_, 0x4D, ""), (n_, 0x50, "shift")], "Liga/desliga o eco de loop do deck.", r(152.0, 80.0, 74.0, 24.0), "4BEAT/EXIT");
            p.c(id("callL"), "callL", format!("CUE/LOOP CALL ◀{sfx}"), dk, vec![(n_, 0x51, ""), (n_, 0x3E, "shift")], "Mídia anterior.", r(232.0, 80.0, 36.0, 24.0), "◀");
            p.c(id("callR"), "callR", format!("CUE/LOOP CALL ▶{sfx}"), dk, vec![(n_, 0x53, ""), (n_, 0x3D, "shift")], "Próxima mídia.", r(274.0, 80.0, 36.0, 24.0), "▶");
            p.c(id("tempo"), "tempo", format!("TEMPO{sfx}"), dk, vec![(k_, 0x00, "")], "Acelera ou desacelera o movimento dos visuais.", r(352.0, 124.0, 22.0, 186.0), "TEMPO");
            p.c(
                id("jog"),
                "jog",
                format!("JOG{sfx}"),
                dk,
                vec![(k_, 0x22, "topo"), (k_, 0x23, "topo"), (k_, 0x21, "lateral"), (k_, 0x29, "shift"), (n_, 0x36, "toque"), (n_, 0x67, "toque+shift")],
                "Topo: a imagem gira junto com o scratch. Backspin: gira forte pra trás com borrão e desacelera. Lateral: empurra a imagem de lado (nudge).",
                o(205.0, 215.0, 100.0),
                "JOG",
            );
            p.c(id("mHot"), "modeHot", format!("HOT CUE (modo){sfx}"), dk, vec![(n_, 0x1B, ""), (n_, 0x69, "shift: keyboard")], "Muda o modo dos pads. SHIFT: keyboard.", r(108.0, 330.0, 64.0, 22.0), "HOT CUE");
            p.c(id("mFx"), "modeFx", format!("PAD FX (modo){sfx}"), dk, vec![(n_, 0x1E, ""), (n_, 0x6B, "shift: pad FX 2")], "Muda o modo dos pads. SHIFT: pad FX 2.", r(176.0, 330.0, 64.0, 22.0), "PAD FX");
            p.c(id("mJump"), "modeJump", format!("BEAT JUMP (modo){sfx}"), dk, vec![(n_, 0x20, ""), (n_, 0x6D, "shift: beat loop")], "Muda o modo dos pads. SHIFT: beat loop.", r(244.0, 330.0, 64.0, 22.0), "BEAT JUMP");
            p.c(id("mSamp"), "modeSamp", format!("SAMPLER (modo){sfx}"), dk, vec![(n_, 0x22, ""), (n_, 0x6F, "shift: key shift")], "Muda o modo dos pads. SHIFT: key shift.", r(312.0, 330.0, 64.0, 22.0), "SAMPLER");
            for i in 0..8usize {
                let (col, row) = ((i % 4) as f32, (i >> 2) as f32);
                p.c(
                    format!("pad{d}_{i}"),
                    "pad",
                    format!("PAD {}{sfx}", i + 1),
                    dk,
                    vec![],
                    &format!(
                        "Depende do modo: Hot cue = flash colorido · Pad FX = o visual do efeito sonoro deste pad (aba Pads e FX) · Beat jump = salto lateral · Sampler = mídia {} · Beat loop = stutter de {} batida(s) · Keyboard/Key shift = muda o tom das cores.",
                        i + 1,
                        LOOPB[i]
                    ),
                    r(108.0 + col * 68.0, 362.0 + row * 52.0, 64.0, 46.0),
                    &(i + 1).to_string(),
                );
            }
            // knobs do mixer: deck 1 na coluna 450, deck 2 na 550 (correção do web)
            let mx = if d == 1 { 550.0 } else { 450.0 };
            let knob = |y: f32, rad: f32| Shape::Circle { x: mx, y, r: rad };
            p.c(id("trim"), "trim", format!("TRIM{sfx}"), dk, vec![(k_, 0x04, "")], "Ganho visual: mais contraste e pancada.", knob(140.0, 15.0), "TRIM");
            p.c(id("hi"), "hi", format!("EQ HI{sfx}"), dk, vec![(k_, 0x07, "")], "Corta ou realça a reação ao agudo (grão, brilho, RGB).", knob(186.0, 15.0), "HI");
            p.c(id("mid"), "mid", format!("EQ MID{sfx}"), dk, vec![(k_, 0x0B, "")], "Corta ou realça a reação ao médio (ondulação, cor).", knob(232.0, 15.0), "MID");
            p.c(id("low"), "low", format!("EQ LOW{sfx}"), dk, vec![(k_, 0x0F, "")], "Cortar o grave segura a tensão (imagem fecha e perde cor); soltar em até 1,5 s explode.", knob(278.0, 15.0), "LOW");
            p.c(id("cfx"), "cfx", format!("CFX (filtro){sfx}"), dk, vec![(0xB6, 0x17 + d, "")], "Esquerda: escurece e borra. Direita: afina e fica só o contorno.", knob(324.0, 17.0), "CFX");
            p.c(id("pfl"), "pfl", format!("CUE de fone{sfx}"), dk, vec![(n_, 0x54, "")], if d == 1 { "Liga/desliga espelho vertical." } else { "Liga/desliga espelho horizontal." }, r(424.0, 356.0, 52.0, 20.0), "CUE");
            p.c(id("fader"), "fader", format!("Fader do canal{sfx}"), dk, vec![(k_, 0x13, "")], "Peso do deck no visual: junto com o crossfader decide qual deck comanda os EQs e o filtro. Tudo baixo escurece a projeção.", r(440.0, 386.0, 20.0, 92.0), "CH");
            p.c(id("load"), "load", format!("LOAD{sfx}"), dk, vec![(0x96, 0x46 + d, "")], if d == 1 { "Próximo tema (com transição)." } else { "Tema anterior (com transição)." }, r(412.0, 78.0, 62.0, 24.0), "LOAD");
        }
        let g = |x: f32, y: f32, w: f32, h: f32| Shape::Rect { x, y, w, h };
        let c = |x: f32, y: f32, r: f32| Shape::Circle { x, y, r };
        p.c("xf".into(), "xf", "CROSSFADER".into(), -1, vec![(0xB6, 0x1F, "")], "Equilibra os decks e, se ligado no painel, mistura dois temas usando as transições.", g(430.0, 488.0, 140.0, 18.0), "CROSSFADER");
        p.c("browse".into(), "browse", "BROWSE".into(), -1, vec![(0xB6, 0x40, ""), (0xB6, 0x64, "shift"), (0x96, 0x41, "aperto"), (0x96, 0x42, "aperto+shift")], "Girar: troca de mídia. Apertar: corte seco para o próximo tema.", c(500.0, 92.0, 20.0), "BROWSE");
        p.c("headMix".into(), "headMix", "HEADPHONES MIX".into(), -1, vec![(0xB6, 0x0C, "")], "Quantidade de grão de filme extra.", c(500.0, 186.0, 14.0), "MIX");
        p.c("fxSel".into(), "fxSel", "BEAT FX SELECT".into(), -1, vec![(0x94, 0x63, ""), (0x94, 0x64, "shift")], "Só no som: o efeito visual é escolhido no painel ou girando o MIC LEVEL.", g(620.0, 24.0, 72.0, 24.0), "FX SELECT");
        p.c("beatL".into(), "beatL", "BEAT ◀".into(), -1, vec![(0x94, 0x4A, "")], "Deixa o efeito mais lento (mais batidas por ciclo).", g(700.0, 24.0, 40.0, 24.0), "BEAT◀");
        p.c("beatR".into(), "beatR", "BEAT ▶".into(), -1, vec![(0x94, 0x4B, "")], "Deixa o efeito mais rápido.", g(746.0, 24.0, 40.0, 24.0), "BEAT▶");
        p.c("fxCh".into(), "fxCh", "BEAT FX CH SELECT".into(), -1, vec![(0x94, 0x10, "CH1"), (0x95, 0x11, "CH2")], "Só informa o canal do efeito; o visual vale para a tela toda.", g(794.0, 24.0, 72.0, 24.0), "CH SELECT");
        p.c("fxLevel".into(), "fxLevel", "LEVEL/DEPTH".into(), -1, vec![(0xB4, 0x02, "")], "Intensidade do efeito visual do FX ON.", c(888.0, 36.0, 15.0), "LEVEL");
        p.c("fxOn".into(), "fxOn", "BEAT FX ON/OFF".into(), -1, vec![(0x94, 0x47, ""), (0x95, 0x47, ""), (0x94, 0x43, "shift"), (0x95, 0x43, "shift")], "Liga/desliga o efeito visual escolhido no FX SELECT, no ritmo do BEAT ◀ ▶.", g(912.0, 24.0, 66.0, 24.0), "FX ON");
        p.c("masterCue".into(), "masterCue", "MASTER CUE".into(), -1, vec![], "Blackout: apaga/acende a projeção.", g(476.0, 130.0, 48.0, 20.0), "M.CUE");
        p.c("micLevel".into(), "micLevel", "MIC LEVEL".into(), -1, vec![], "Escolhe o Beat FX visual girando (a lista da aba Pads e FX). Se não acender, use Aprender: na FLX4 este knob pode não mandar MIDI.", c(560.0, 470.0, 14.0), "MIC");
        p.c("smartFader".into(), "smartFader", "SMART FADER".into(), -1, vec![], "Liga/desliga a troca automática de tema a cada 32 batidas.", g(470.0, 228.0, 60.0, 20.0), "SMART FADER");
        p.c("smartCfx".into(), "smartCfx", "SMART CFX".into(), -1, vec![], "Liga/desliga o caleidoscópio.", g(470.0, 314.0, 60.0, 20.0), "SMART CFX");
        p
    }

    #[allow(clippy::too_many_arguments)]
    fn c(&mut self, id: String, base: &'static str, name: String, deck: i8, msgs: Vec<(u8, u8, &'static str)>, fx: &str, shape: Shape, label: &str) {
        let i = self.ctls.len();
        for &(st, d1, v) in &msgs {
            self.lut.insert((st, d1), (i, v));
        }
        self.idx.insert(id.clone(), i);
        self.ctls.push(Ctl { id, base, name, deck, msgs, fx: fx.to_string(), shape, label: label.to_string() });
    }

    pub fn index(&self, id: &str) -> Option<usize> {
        self.idx.get(id).copied()
    }
    pub fn is_skipped(&self, k: (u8, u8)) -> bool {
        self.skip.contains(&k)
    }
    pub fn lookup(&self, k: (u8, u8)) -> Option<(usize, &'static str)> {
        self.lut.get(&k).copied()
    }

    /// Grava um mapeamento aprendido (substitui o anterior desse controle).
    pub fn learn(&mut self, id: &str, k: (u8, u8)) {
        let Some(i) = self.index(id) else { return };
        self.forget(id);
        self.lut.insert(k, (i, "aprendido"));
        self.learned.insert(id.to_string(), k);
    }

    pub fn forget(&mut self, id: &str) {
        if let Some(k) = self.learned.remove(id) {
            if self.lut.get(&k).map(|(_, v)| *v == "aprendido").unwrap_or(false) {
                self.lut.remove(&k);
            }
        }
    }

    pub fn has_map(&self, i: usize) -> bool {
        let c = &self.ctls[i];
        !c.msgs.is_empty() || c.base == "pad" || self.learned.contains_key(&c.id)
    }

    /// Carrega `P.flx.learned` do web ({"masterCue": "150:99", …}).
    pub fn load_learned(&mut self, v: &serde_json::Value) {
        for id in self.learned.keys().cloned().collect::<Vec<_>>() {
            self.forget(&id);
        }
        if let Some(m) = v.as_object() {
            for (id, key) in m {
                if let Some(k) = key.as_str().and_then(parse_key) {
                    self.learn(id, k);
                }
            }
        }
    }

    pub fn learned_json(&self) -> serde_json::Value {
        let mut m = serde_json::Map::new();
        let mut ids: Vec<_> = self.learned.keys().collect();
        ids.sort();
        for id in ids {
            m.insert(id.clone(), serde_json::Value::String(key_string(self.learned[id])));
        }
        serde_json::Value::Object(m)
    }
}
