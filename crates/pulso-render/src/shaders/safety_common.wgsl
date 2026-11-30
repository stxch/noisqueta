// Camada de segurança visual (limitador de flash), comum aos três estágios.
//
// Mede o quadro pronto (`pre`), conta as transições de luminância e de vermelho
// saturado no último segundo e, se um novo flash passaria do limite, escurece o
// quadro (luminância) ou tira a saturação do vermelho. Tudo na GPU, no mesmo
// quadro, sem leitura pela CPU.
//
// Critério inspirado na WCAG 2.3.1: uma transição é uma variação de ≥ 10% da
// luminância relativa média (linear) com o lado escuro abaixo de 0,8; um flash
// é um par de transições. O limite é de `limit` flashes por segundo. Usar a
// média da tela inteira é conservador: um flash de 10% da área já conta.

struct St {
  k: f32, desat: f32, e: f32, dir: f32,
  re: f32, rdir: f32, desat_until: f32, lout: f32,
  lpre: f32, red: f32, clamped: f32, flashes: f32,
  ti: u32, ri: u32, init: u32, last_t: f32,
  times: array<f32, 16>,
  rtimes: array<f32, 16>,
};

const GRID_X: u32 = 16u;
const GRID_Y: u32 = 9u;
const PARTS: u32 = 144u;
