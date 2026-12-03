//! Room Mapping: superfícies do quarto onde o projetor desenha (quadro, porta,
//! cama, teto…). Só dados: posição dos 4 cantos em coordenadas da saída do
//! projetor (0..1, origem no canto superior esquerdo), fonte e opacidade.
//! Desligado por padrão; sem ele ligado, nada do mapping roda nem é alocado.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Surface {
    pub name: String,
    /// Cantos: superior esquerdo, superior direito, inferior direito, inferior esquerdo.
    pub quad: [[f32; 2]; 4],
    pub opacity: f32,
    /// Máscara: pinta de preto por cima (tomada, espelho, rosto, lente…).
    pub mask: bool,
    /// Desligada sem apagar.
    pub off: bool,
    /// Fonte: "final" (o visual de sempre), "tema" (o tema puro, sem o passe
    /// final), "camera:<nome>", "cor" ou "teste" (grade de calibração).
    pub source: String,
    /// Recorte da fonte: x, y, largura, altura em 0..1 (um tema, várias regiões).
    pub crop: [f32; 4],
    /// Cor da fonte "cor".
    pub color: [f32; 3],
    /// Malha para superfície curva/torta: (n+1)×(n+1) pontos em linhas, do
    /// topo para baixo. Vazia = só os 4 cantos (corner pin).
    pub mesh: Vec<[f32; 2]>,
    pub mesh_n: u8,
    /// Canto 3D: posição 3D dos 4 cantos (mesma ordem de `quad`), em unidades
    /// da sala com a quina em (0,0,0): x cresce para a parede direita, y para
    /// baixo é negativo, z para dentro da sala. None = superfície comum.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub p3: Option<[[f32; 3]; 4]>,
}

impl Surface {
    /// Liga a malha n×n (2 a 6 células por lado), começando do quadrilátero atual.
    pub fn set_mesh(&mut self, n: u8) {
        if n < 2 {
            self.mesh.clear();
            self.mesh_n = 0;
            return;
        }
        let n = n.min(6);
        let q = self.quad;
        let lerp = |a: [f32; 2], b: [f32; 2], t: f32| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
        let mut m = Vec::with_capacity(((n + 1) * (n + 1)) as usize);
        for r in 0..=n {
            let v = r as f32 / n as f32;
            let (l, rr) = (lerp(q[0], q[3], v), lerp(q[1], q[2], v));
            for c in 0..=n {
                m.push(lerp(l, rr, c as f32 / n as f32));
            }
        }
        self.mesh = m;
        self.mesh_n = n;
    }

    fn has_mesh(&self) -> bool {
        self.mesh_n >= 2 && self.mesh.len() == ((self.mesh_n as usize + 1) * (self.mesh_n as usize + 1))
    }

    /// Pontos editáveis: os da malha, ou os 4 cantos.
    pub fn points(&self) -> Vec<[f32; 2]> {
        if self.has_mesh() { self.mesh.clone() } else { self.quad.to_vec() }
    }

    /// Move o ponto `k` (índice de `points`). Na malha, os 4 cantos da malha
    /// também atualizam o quadrilátero (seleção e arrastar a superfície inteira).
    pub fn set_point(&mut self, k: usize, p: [f32; 2]) {
        if self.has_mesh() {
            if let Some(x) = self.mesh.get_mut(k) {
                *x = p;
            }
            let n = self.mesh_n as usize;
            self.quad = [self.mesh[0], self.mesh[n], self.mesh[(n + 1) * (n + 1) - 1], self.mesh[n * (n + 1)]];
        } else if k < 4 {
            self.quad[k] = p;
        }
    }

    /// Move a superfície inteira.
    pub fn shift(&mut self, d: [f32; 2]) {
        for c in self.quad.iter_mut().chain(self.mesh.iter_mut()) {
            c[0] += d[0];
            c[1] += d[1];
        }
    }

    /// Células para desenhar: (4 cantos na saída, recorte da fonte em 0..1).
    /// Sem malha, uma célula só com o recorte da superfície.
    pub fn cells(&self) -> Vec<([[f32; 2]; 4], [f32; 4])> {
        let cr = self.crop;
        if !self.has_mesh() {
            return vec![(self.quad, cr)];
        }
        let n = self.mesh_n as usize;
        let at = |r: usize, c: usize| self.mesh[r * (n + 1) + c];
        let mut out = Vec::with_capacity(n * n);
        for r in 0..n {
            for c in 0..n {
                let quad = [at(r, c), at(r, c + 1), at(r + 1, c + 1), at(r + 1, c)];
                let (u0, v0) = (c as f32 / n as f32, r as f32 / n as f32);
                let s = 1.0 / n as f32;
                out.push((quad, [cr[0] + u0 * cr[2], cr[1] + v0 * cr[3], s * cr[2], s * cr[3]]));
            }
        }
        out
    }
}

impl Default for Surface {
    fn default() -> Self {
        Self { name: "superfície".into(), quad: [[0.3, 0.3], [0.7, 0.3], [0.7, 0.7], [0.3, 0.7]], opacity: 1.0, mask: false, off: false, source: "final".into(), crop: [0.0, 0.0, 1.0, 1.0], color: [0.79, 0.64, 0.88], mesh: Vec::new(), mesh_n: 0, p3: None }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RoomConfig {
    /// Mapping ligado (opt-in; nunca liga sozinho ao achar um projetor).
    pub enabled: bool,
    pub surfaces: Vec<Surface>,
    /// Salas salvas com nome (quarto, festa…), com a proporção da tela.
    pub presets: BTreeMap<String, RoomPreset>,
    /// Coreografia das superfícies com a música.
    pub choreo: crate::choreo::ChoreoMode,
    /// 0 = brilho fixo … 1 = coreografia inteira.
    pub choreo_amount: f32,
    /// Brilho mínimo de cada superfície (a sala nunca apaga de todo).
    pub choreo_floor: f32,
    /// Foco da gravação entre o DJ e o mapping (Dual Director).
    pub focus: crate::choreo::FocusMode,
    /// Regiões de atenção na imagem da câmera (rosto, mãos, controladora),
    /// x, y, largura, altura em 0..1. Vazio = a imagem inteira.
    pub cam_regions: Vec<CamRegion>,
    /// Baixa o brilho da projeção quando essas regiões estouram no vídeo.
    pub cam_guard: bool,
    /// Brilho máximo da projeção (0..1).
    pub proj_max: f32,
    /// Canto 3D: de onde se olha (ilusão de perspectiva), em unidades da sala
    /// (paredes de 1×1, quina em 0,0,0). Padrão: na frente da quina, na altura do rosto.
    pub eye: [f32; 3],
    /// Fonte "tela" (experimental): região da área de trabalho espelhada
    /// (x, y, largura, altura em pixels), ex.: as waveforms do Rekordbox.
    pub screen_region: [i32; 4],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct CamRegion {
    pub name: String,
    pub rect: [f32; 4],
}

/// Perfis de intenção: um clique ajusta coreografia, brilho e foco.
pub const INTENTS: [(&str, &str); 3] = [
    ("atmosfera", "Sala acesa e calma; o vídeo mostra o DJ."),
    ("impacto", "Build-up sobe e o drop toma a sala; foco automático."),
    ("camera", "Projeção contida e protegendo a exposição da câmera; vídeo no DJ."),
];

impl RoomConfig {
    pub fn apply_intent(&mut self, key: &str) {
        use crate::choreo::{ChoreoMode, FocusMode};
        match key {
            "atmosfera" => {
                self.choreo = ChoreoMode::Unissono;
                self.choreo_amount = 0.35;
                self.choreo_floor = 0.35;
                self.proj_max = 0.75;
                self.focus = FocusMode::Dj;
            }
            "impacto" => {
                self.choreo = ChoreoMode::TomarSala;
                self.choreo_amount = 1.0;
                self.choreo_floor = 0.1;
                self.proj_max = 1.0;
                self.focus = FocusMode::Auto;
            }
            "camera" => {
                self.choreo = ChoreoMode::Livre;
                self.proj_max = 0.55;
                self.cam_guard = true;
                self.focus = FocusMode::Dj;
            }
            _ => {}
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct RoomPreset {
    pub surfaces: Vec<Surface>,
    /// Resolução da saída quando foi salva (para avisar se mudou).
    pub size: [u32; 2],
}

impl Default for RoomConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            surfaces: Vec::new(),
            presets: BTreeMap::new(),
            choreo: Default::default(),
            choreo_amount: 0.8,
            choreo_floor: 0.15,
            focus: Default::default(),
            cam_regions: Vec::new(),
            cam_guard: true,
            proj_max: 1.0,
            eye: [-1.4, -0.75, 1.4],
            screen_region: [0, 0, 0, 0],
        }
    }
}

impl RoomConfig {
    /// Uma superfície nova no meio da tela, com nome único.
    /// Canto 3D: cria teto, parede esquerda e parede direita de uma quina,
    /// com os pontos de encontro já colados e a posição 3D de cada canto.
    /// Arraste a quina e as pontas para encaixar no quarto.
    pub fn add_corner(&mut self) {
        // pontos na tela (0..1): quina Q, pontas L e R das emendas do teto,
        // ponta F do teto, rodapé das paredes (Lb, Qb, Rb)
        let (f, r, q, l) = ([0.14, 0.08], [0.90, 0.31], [0.64, 0.48], [0.15, 0.40]);
        let (lb, qb, rb) = ([0.15, 0.92], [0.64, 0.92], [0.90, 0.92]);
        // 3D: quina em (0,0,0); parede esquerda no plano z=0 (x de -1 a 0),
        // parede direita no plano x=0 (z de 0 a 1), teto no plano y=0
        let (q3, l3, r3, f3) = ([0.0, 0.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [-1.0, 0.0, 1.0]);
        let (lb3, qb3, rb3) = ([-1.0, -1.0, 0.0], [0.0, -1.0, 0.0], [0.0, -1.0, 1.0]);
        let mk = |name: &str, quad: [[f32; 2]; 4], p3: [[f32; 3]; 4]| Surface { name: name.into(), quad, p3: Some(p3), source: "canto:visual".into(), ..Default::default() };
        self.surfaces.push(mk("teto", [f, r, q, l], [f3, r3, q3, l3]));
        self.surfaces.push(mk("parede esquerda", [l, q, qb, lb], [l3, q3, qb3, lb3]));
        self.surfaces.push(mk("parede direita", [q, r, rb, qb], [q3, r3, rb3, qb3]));
    }

    /// Pontos colados ao ponto `k` da superfície `i`: os de outras superfícies
    /// que estão no mesmo lugar (até `eps`). Arrastar um move todos juntos.
    pub fn glued(&self, i: usize, k: usize, eps: f32) -> Vec<(usize, usize)> {
        let Some(p) = self.surfaces.get(i).and_then(|s| s.points().get(k).copied()) else { return vec![] };
        let mut out = Vec::new();
        for (j, s) in self.surfaces.iter().enumerate() {
            if j == i {
                continue;
            }
            for (m, c) in s.points().iter().enumerate() {
                if ((c[0] - p[0]).powi(2) + (c[1] - p[1]).powi(2)).sqrt() <= eps {
                    out.push((j, m));
                }
            }
        }
        out
    }

    pub fn add(&mut self, name: &str, mask: bool) -> usize {
        let n = self.surfaces.len();
        let off = 0.04 * (n % 5) as f32;
        let mut s = Surface { name: format!("{name} {}", n + 1), mask, ..Default::default() };
        for c in &mut s.quad {
            c[0] += off;
            c[1] += off;
        }
        self.surfaces.push(s);
        n
    }

    /// Canto mais perto de `p` (0..1) dentro de `radius`: (superfície, canto).
    pub fn pick_corner(&self, p: [f32; 2], radius: f32) -> Option<(usize, usize)> {
        let mut best: Option<(usize, usize, f32)> = None;
        for (i, s) in self.surfaces.iter().enumerate() {
            for (k, c) in s.points().iter().enumerate() {
                let d = ((c[0] - p[0]).powi(2) + (c[1] - p[1]).powi(2)).sqrt();
                if d <= radius && best.is_none_or(|b| d < b.2) {
                    best = Some((i, k, d));
                }
            }
        }
        best.map(|b| (b.0, b.1))
    }

    /// Ponto dentro de alguma superfície (para arrastar a superfície inteira).
    pub fn pick_surface(&self, p: [f32; 2]) -> Option<usize> {
        self.surfaces.iter().rposition(|s| inside(&s.quad, p))
    }

    pub fn save_preset(&mut self, name: &str, size: [u32; 2]) {
        let n = name.trim();
        if !n.is_empty() {
            self.presets.insert(n.chars().take(40).collect(), RoomPreset { surfaces: self.surfaces.clone(), size });
        }
    }

    pub fn load_preset(&mut self, name: &str) -> Option<[u32; 2]> {
        let p = self.presets.get(name)?.clone();
        self.surfaces = p.surfaces;
        Some(p.size)
    }
}

/// Ponto dentro de um quadrilátero convexo ou côncavo (paridade de cruzamentos).
pub fn inside(q: &[[f32; 2]; 4], p: [f32; 2]) -> bool {
    let mut c = false;
    for i in 0..4 {
        let (a, b) = (q[i], q[(i + 3) % 4]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
            c = !c;
        }
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canto_3d_cria_tres_faces_coladas_na_quina() {
        let mut r = RoomConfig::default();
        r.add_corner();
        assert_eq!(r.surfaces.len(), 3);
        // a quina é o canto 2 do teto (sup-esq/sup-dir/inf-dir/inf-esq) e está colada às duas paredes
        let g = r.glued(0, 2, 0.01);
        assert_eq!(g.len(), 2, "{g:?}");
        // cada face tem a quina em (0,0,0)
        for s in &r.surfaces {
            assert!(s.p3.unwrap().contains(&[0.0, 0.0, 0.0]));
        }
        let txt = serde_json::to_string(&r).unwrap();
        assert_eq!(serde_json::from_str::<RoomConfig>(&txt).unwrap(), r);
    }

    #[test]
    fn malha_divide_em_celulas_continuas_e_move_pontos() {
        let mut s = Surface::default();
        s.set_mesh(3);
        assert_eq!(s.points().len(), 16);
        let cells = s.cells();
        assert_eq!(cells.len(), 9);
        // células vizinhas dividem a borda; recortes cobrem 0..1
        assert_eq!(cells[0].0[1], cells[1].0[0]);
        assert!((cells[8].1[0] + cells[8].1[2] - 1.0).abs() < 1e-5);
        // mexer o ponto do meio deforma só as células dele; o canto da malha move o quad
        s.set_point(5, [0.45, 0.45]);
        assert_eq!(s.cells()[0].0[2], [0.45, 0.45]);
        s.set_point(15, [0.9, 0.9]);
        assert_eq!(s.quad[2], [0.9, 0.9]);
        s.set_mesh(0);
        assert_eq!(s.cells().len(), 1);
    }

    #[test]
    fn pega_o_canto_mais_perto_e_a_superficie_por_dentro() {
        let mut r = RoomConfig::default();
        r.add("quadro", false);
        r.add("porta", false);
        let c = r.surfaces[1].quad[2];
        assert_eq!(r.pick_corner([c[0] + 0.01, c[1]], 0.03), Some((1, 2)));
        assert_eq!(r.pick_corner([0.0, 0.0], 0.03), None);
        assert_eq!(r.pick_surface([0.5, 0.5]), Some(1), "a de cima ganha");
        assert_eq!(r.pick_surface([0.05, 0.05]), None);
        r.save_preset("quarto", [1920, 1080]);
        r.surfaces.clear();
        assert_eq!(r.load_preset("quarto"), Some([1920, 1080]));
        assert_eq!(r.surfaces.len(), 2);
        let txt = serde_json::to_string(&r).unwrap();
        assert_eq!(serde_json::from_str::<RoomConfig>(&txt).unwrap(), r);
    }
}
