// Partes comuns a todos os shaders (porte do HEAD do index.html).
//
// Convenções do porte GLSL -> WGSL:
// - FC emula gl_FragCoord: origem no canto INFERIOR esquerdo, como no WebGL.
// - Texturas renderizadas pelo Pulso (feedback, temas) são lidas com o y
//   invertido (tfb/tsamp), porque no wgpu a linha 0 da textura é a de cima.
// - A mídia (imagem/vídeo) não inverte: no WebGL ela também entra sem flip.
// - mod() do GLSL vira gmod() (o % do WGSL trunca para negativos).
// - Toda leitura de textura usa textureSampleLevel (pode ficar dentro de if).

const TAU: f32 = 6.2831853;

var<private> FC: vec2f;

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
  // triângulo que cobre a tela toda
  let x = f32((i << 1u) & 2u);
  let y = f32(i & 2u);
  return vec4f(x * 2.0 - 1.0, y * 2.0 - 1.0, 0.0, 1.0);
}

fn gmod(x: f32, y: f32) -> f32 { return x - y * floor(x / y); }
fn gmod2(x: vec2f, y: f32) -> vec2f { return x - y * floor(x / y); }

fn hash(p: vec2f) -> f32 { return fract(sin(dot(p, vec2f(127.1, 311.7))) * 43758.5453); }

fn noise(p: vec2f) -> f32 {
  // Cada canto vem de um floor() próprio. Com `i + vec2(1,0)` o compilador do
  // driver reescreve dot(i+1,k) como dot(i,k)+127.1, arredonda diferente da
  // célula vizinha e o hash(sin*43758) muda: aparecem costuras retas no ruído.
  // floor(p + 1) dá o mesmo valor exato e o compilador não consegue reescrever.
  let i = floor(p);
  let i10 = floor(p + vec2f(1.0, 0.0));
  let i01 = floor(p + vec2f(0.0, 1.0));
  let i11 = floor(p + vec2f(1.0, 1.0));
  var f = p - i;
  f = f * f * (3.0 - 2.0 * f);
  return mix(mix(hash(i), hash(i10), f.x), mix(hash(i01), hash(i11), f.x), f.y);
}

// mat2(c,-s,s,c) do GLSL: as duas são column-major
fn rot(a: f32) -> mat2x2f { let c = cos(a); let s = sin(a); return mat2x2f(c, -s, s, c); }

fn hue(c: vec3f, h: f32) -> vec3f {
  let toY = mat3x3f(0.299, 0.596, 0.211, 0.587, -0.274, -0.523, 0.114, -0.322, 0.312);
  let toR = mat3x3f(1.0, 1.0, 1.0, 0.956, -0.272, -1.106, 0.621, -0.647, 1.703);
  var y = toY * c;
  let a = h * TAU;
  let cs = cos(a);
  let sn = sin(a);
  y = vec3f(y.x, y.y * cs - y.z * sn, y.y * sn + y.z * cs);
  return toR * y;
}

fn mir(u: vec2f) -> vec2f { return 1.0 - abs(gmod2(u, 2.0) - 1.0); }
fn lum(c: vec3f) -> f32 { return dot(c, vec3f(0.299, 0.587, 0.114)); }
fn line1(d: f32, w: f32) -> f32 { return 1.0 - smoothstep(0.0, w, d); }
