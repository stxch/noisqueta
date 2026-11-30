// Recorte (família Câmera): limiar duro — só as luzes do set sobram como
// manchas lilás sobre o preto esverdeado. O grave move o corte (mais da cena
// aparece no kick), o agudo espalha pontinhos, o breakdown fecha quase tudo.
// Silhuetas continuam reconhecíveis. Extra: suavidade da borda das manchas.

fn proc_(p: vec2f) -> vec3f { return cam_proc(p); }

fn theme(uv: vec2f, p_in: vec2f) -> vec3f {
  var p = p_in;
  p = rot(u.rot * 0.3) * p;
  p = kal(p);
  // desfoque leve antes do corte: manchas orgânicas, não pixels soltos
  let d = 0.004;
  var l = lum(src(p)) * 0.4;
  l += (lum(src(p + vec2f(d, 0.0))) + lum(src(p - vec2f(d, 0.0))) + lum(src(p + vec2f(0.0, d))) + lum(src(p - vec2f(0.0, d)))) * 0.15;
  var th = 0.58 - u.zoom * (u.b * 0.18 + u.beat * 0.12) + (0.5 - u.m) * u.warp * 0.08;
  th += tension() * 0.12 - drop_k() * 0.15;
  let soft = 0.01 + u.solar * 0.08;
  var ink = smoothstep(th, th + soft, l + sensor(2.0) * 0.06);
  // pontinhos no agudo
  let sp = step(0.997 - u.h * u.rgb * 0.01, hash(floor(FC / 3.0) + floor(u.t * 12.0)));
  ink = max(ink, sp * step(th - 0.25, l));
  var col = mix(u.cb.rgb, mix(u.cm.rgb, u.ch.rgb, smoothstep(th, th + 0.2, l)), ink);
  col = mix(vec3f(ink), col, u.mix);
  col = mix(col, max(col, fbk(uv, 1.0, 0.0) * 0.7), u.trail);
  return col;
}
