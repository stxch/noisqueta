// Espelho 360 (família Câmera): lente convexa de câmera 360. No groove é uma
// bolha suave com o centro intacto (DJ e controladora legíveis); o build-up
// vai fechando a imagem em planeta e no drop o "tiny planet" abre inteiro por
// ~2 s e volta. Extra: quanto de planeta fica sempre.

fn proc_(p: vec2f) -> vec3f { return cam_proc(p); }

fn theme(uv: vec2f, p_in: vec2f) -> vec3f {
  let ar = u.res.x / u.res.y;
  var p = p_in;
  let r = length(p);
  let a = atan2(p.y, p.x);
  // planeta: ângulo vira a horizontal, raio vira a altura (centro = chão)
  let spin = u.t * 0.05 * (0.3 + u.m * u.warp) + u.rot * 0.3;
  let plan = vec2f(fract((a / TAU) + spin) * ar - ar * 0.5, atan(r * 2.4) / (TAU * 0.25) - 0.5);
  // bolha convexa: aperta as bordas, centro quase sem mudar
  let k = 0.35 + 0.25 * u.zoom * u.b;
  let bulge = p * (1.0 - k * smoothstep(0.0, 1.0, r * r));
  let amt = clamp(u.solar * 0.35 + tension() * 0.45 + drop_k() * 0.95, 0.0, 1.0);
  var q = mix(bulge, plan, smoothstep(0.0, 1.0, amt));
  q = kal(q);
  let c = src(q);
  // identidade da família: duotone + grão, mais limpo que a Visão Noturna
  var l = lum(c) * (1.1 + u.zoom * (u.b * 0.35 + u.beat * 0.2));
  l = smoothstep(0.04, 0.95, l);
  l = clamp(l + sensor(1.0 + u.solar) * (0.12 + u.rgb * u.h * 0.15) * (1.2 - l * 0.6), 0.0, 1.0);
  var col = mix(c, duo3(l), u.mix);
  col = mix(col, max(col, fbk(uv, 1.0, 0.0) * 0.8), u.trail);
  // borda da lente: anel escuro
  col *= 1.0 - smoothstep(0.55, 0.9, r) * 0.7;
  return col;
}
