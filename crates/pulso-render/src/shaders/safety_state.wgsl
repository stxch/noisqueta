// Estágio 2 (uma invocação): junta as medidas, conta as transições do último
// segundo e decide o ganho (`k`) e a dessaturação do vermelho deste quadro.

struct SU { t: f32, limit: f32, enabled: f32, red_guard: f32 };

@group(0) @binding(0) var<uniform> su: SU;
@group(0) @binding(2) var<storage, read> parts: array<vec4f, 144>;
@group(0) @binding(3) var<storage, read_write> st: St;

const STEP: f32 = 0.1;      // variação de luminância que conta como transição
const DARK: f32 = 0.8;      // o lado escuro precisa estar abaixo disto
const RED_STEP: f32 = 0.2;  // variação da área de vermelho saturado

fn recent(t: f32, red: bool) -> u32 {
  var n = 0u;
  for (var i = 0u; i < 16u; i++) {
    let ti = select(st.times[i], st.rtimes[i], red);
    if (t - ti < 1.0) { n++; }
  }
  return n;
}

fn push(t: f32, red: bool) {
  if (red) {
    st.rtimes[st.ri % 16u] = t;
    st.ri = st.ri + 1u;
  } else {
    st.times[st.ti % 16u] = t;
    st.ti = st.ti + 1u;
  }
}

@compute @workgroup_size(1)
fn cs_state() {
  var l = 0.0;
  var r = 0.0;
  for (var i = 0u; i < PARTS; i++) {
    l += parts[i].x;
    r += parts[i].y;
  }
  l = l / f32(PARTS);
  r = r / f32(PARTS);
  let t = su.t;
  if (st.init == 0u || t < st.last_t - 0.5) {
    // primeiro quadro (ou relógio voltou): estado limpo
    for (var i = 0u; i < 16u; i++) { st.times[i] = -100.0; st.rtimes[i] = -100.0; }
    st.e = l; st.dir = -1.0; st.re = r; st.rdir = -1.0;
    st.desat_until = -100.0; st.ti = 0u; st.ri = 0u; st.init = 1u;
  }
  st.lpre = l;
  st.red = r;
  // com `limit` flashes por segundo cabem 2·limit transições; fica uma abaixo
  let max_t = u32(max(2.0 * su.limit - 1.0, 1.0));
  let on = su.enabled > 0.5;

  // luminância: só um flash novo (subida) pode ser contido, escurecendo o quadro
  var k = 1.0;
  var clamped = 0.0;
  if (on && st.dir <= 0.0 && l - st.e >= STEP && st.e < DARK && recent(t, false) >= max_t) {
    let alvo = st.e + STEP * 0.9;
    k = pow(clamp(alvo / max(l, 1e-4), 0.0, 1.0), 1.0 / 2.2);
    clamped = 1.0;
  }
  let lo = l * pow(k, 2.2);
  if (st.dir <= 0.0) {
    if (lo - st.e >= STEP && st.e < DARK) { push(t, false); st.dir = 1.0; st.e = lo; }
    else { st.e = min(st.e, lo); }
  } else {
    if (st.e - lo >= STEP && lo < DARK) { push(t, false); st.dir = -1.0; st.e = lo; }
    else { st.e = max(st.e, lo); }
  }

  // vermelho saturado: se passar do limite, tira a saturação por 1 s
  var desat = 0.0;
  if (on && su.red_guard > 0.5) {
    if (t < st.desat_until) {
      desat = 1.0;
    } else if (st.rdir <= 0.0 && r - st.re >= RED_STEP && recent(t, true) >= max_t) {
      desat = 1.0;
      st.desat_until = t + 1.0;
    }
  }
  let ro = r * (1.0 - desat);
  if (st.rdir <= 0.0) {
    if (ro - st.re >= RED_STEP) { push(t, true); st.rdir = 1.0; st.re = ro; }
    else { st.re = min(st.re, ro); }
  } else {
    if (st.re - ro >= RED_STEP) { push(t, true); st.rdir = -1.0; st.re = ro; }
    else { st.re = max(st.re, ro); }
  }

  st.k = k;
  st.desat = desat;
  st.lout = lo;
  st.clamped = clamped;
  st.flashes = f32(recent(t, false)) * 0.5;
  st.last_t = t;
}
