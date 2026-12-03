//! Uniforms com o mesmo layout dos structs `U` (temas) e `O` (passe final) do WGSL.

use bytemuck::{Pod, Zeroable};

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct ThemeUniforms {
    pub res: [f32; 2],
    pub texres: [f32; 2],
    pub mir: f32,
    pub has: f32,
    pub t: f32,
    pub b: f32,
    pub m: f32,
    pub h: f32,
    pub beat: f32,
    pub sn: f32,
    pub sc: f32,
    pub bc: f32,
    pub hue: f32,
    pub rot: f32,
    pub zoom: f32,
    pub warp: f32,
    pub rgb: f32,
    pub glitch: f32,
    pub solar: f32,
    pub mix: f32,
    pub trail: f32,
    pub kal: f32,
    pub cb: [f32; 4],
    pub cm: [f32; 4],
    pub ch: [f32; 4],
    /// Extras da família Câmera: tensão do build-up, segundos desde o drop,
    /// segundos desde o último corte de câmera, relógio (segundos do dia).
    pub ext: [f32; 4],
    /// Data para os carimbos: ano (2 dígitos), mês, dia; índice da câmera.
    pub ext2: [f32; 4],
    /// Lente da câmera no ar: tipo (0 nenhuma, 1 olho de peixe, 2 câmera 360,
    /// 3 espelho de ônibus), intensidade 0..1, dinamismo dos cortes 0..1, livre.
    pub lens: [f32; 4],
    /// Visão (tema Spectral): `vis[0]` = (nº de caixas, nº de corpos, fonte
    /// 0 ornamento / 1 detecção real, livre); `vis[1..9]` caixas (x0, y0, x1,
    /// y1 em 0..1, y para baixo); `vis[9..17]` (confiança, papel 0 dancer / 1
    /// DJ, alfa, id); `vis[17..53]` 3 corpos × 12 pontos (x, y, confiança, 0).
    pub vis: [[f32; 4]; 128],
}

impl Default for ThemeUniforms {
    fn default() -> Self {
        Zeroable::zeroed()
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct OutUniforms {
    pub res: [f32; 2],
    pub off: [f32; 2],
    pub flash: f32,
    pub con: f32,
    pub gr: f32,
    pub b2: f32,
    pub h2: f32,
    pub t2: f32,
    pub filt: f32,
    pub tens: f32,
    pub int: f32,
    pub boom: f32,
    pub rot2: f32,
    pub rad: f32,
    pub huej: f32,
    pub mirx: f32,
    pub miry: f32,
    pub p1: f32,
    pub a1: f32,
    pub p2: f32,
    pub a2: f32,
    pub rate: f32,
    pub black: f32,
    pub pad: [f32; 3],
    pub tint: [f32; 4],
    /// Ajuste de imagem: brilho (soma), contraste, saturação, gama (neutro 0,1,1,1).
    pub adj: [f32; 4],
}

impl Default for OutUniforms {
    /// Valores neutros: controladora parada, como o web sem MIDI.
    fn default() -> Self {
        Self {
            res: [1.0, 1.0],
            off: [0.0; 2],
            flash: 0.0,
            con: 0.0,
            gr: 0.0,
            b2: 0.0,
            h2: 0.0,
            t2: 0.0,
            filt: 0.0,
            tens: 0.0,
            int: 1.0,
            boom: 0.0,
            rot2: 0.0,
            rad: 0.0,
            huej: 0.0,
            mirx: 0.0,
            miry: 0.0,
            p1: 0.0,
            a1: 0.0,
            p2: 0.0,
            a2: 0.0,
            rate: 2.1,
            black: 0.0,
            adj: [0.0, 1.0, 1.0, 1.0],
            pad: [0.0; 3],
            tint: [1.0; 4],
        }
    }
}

/// Struct `TR` do transition.wgsl.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct TrUniforms {
    pub res: [f32; 2],
    pub p: f32,
    pub mode: f32,
    pub t: f32,
    pub bt: f32,
    pub pad: [f32; 2],
    pub c1: [f32; 4],
    pub c2: [f32; 4],
    pub c3: [f32; 4],
}

const _: () = assert!(std::mem::size_of::<TrUniforms>() == 80);
const _: () = assert!(std::mem::size_of::<ThemeUniforms>() == 192 + 2048);
const _: () = assert!(std::mem::size_of::<OutUniforms>() == 144);
