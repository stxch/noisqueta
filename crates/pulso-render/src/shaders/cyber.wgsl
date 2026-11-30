// Cybershot (família Câmera): compacta digital dos anos 2000 com flash na
// cara — centro estourado, fundo afundando no preto, blocos de JPEG no escuro,
// ruído colorido e a data laranja no canto. O kick dispara o "flash" (o
// limitador de segurança segura a frequência). Extra: compressão JPEG.

fn proc_(p: vec2f) -> vec3f { return cam_proc(p); }

fn theme(uv: vec2f, p_in: vec2f) -> vec3f {
  var p = p_in;
  p = kal(p);
  // blocos de 8×8 no escuro: a imagem é lida pelo centro do bloco
  let blk = 8.0 + u.solar * 16.0;
  let bp = (floor(FC / blk) + 0.5) * blk;
  var pb = bp / u.res - 0.5;
  pb.x *= u.res.x / u.res.y;
  let fine = src(p);
  let coarse = src(pb);
  let dark = 1.0 - smoothstep(0.08, 0.35, lum(fine));
  var c = mix(fine, coarse, dark * (0.4 + u.solar * 0.6));
  // flash: centro estoura, borda afunda
  let r = length(p_in);
  let fl = 0.55 + u.zoom * (u.beat * 0.6 + u.b * 0.2) + drop_k() * 0.5;
  c *= mix(1.0 + fl, 0.35, smoothstep(0.1, 0.75, r));
  c = clamp((c - 0.5) * 1.35 + 0.5, vec3f(0.0), vec3f(1.0));
  // franja roxa nas bordas claras
  let edge = smoothstep(0.7, 1.0, lum(c)) * smoothstep(0.2, 0.6, r);
  c += vec3f(0.25, 0.0, 0.35) * edge * 0.5;
  // ruído colorido do sensor barato
  let fr = floor(u.t * 24.0);
  c += (vec3f(hash(FC + fr), hash(FC + fr + 7.0), hash(FC + fr + 13.0)) - 0.5) * (0.06 + 0.1 * dark) * (1.0 + u.rgb * u.h);
  c = mix(c, duo3(lum(c)) * 1.05, u.mix);
  c = mix(c, max(c, fbk(uv, 1.0, 0.0) * 0.7), u.trail);
  // data laranja no canto inferior direito: 'AA MM DD
  let sc = stamp_scale() * 1.4;
  let w = 4.0 * sc;
  let org = vec2f(u.res.x - 4.0 * sc - 9.0 * w, 4.0 * sc);
  var txt = chr(org, sc, 19u);
  txt = max(txt, num2(org + vec2f(w, 0.0), sc, u.ext2.x));
  txt = max(txt, num2(org + vec2f(4.0 * w, 0.0), sc, u.ext2.y));
  txt = max(txt, num2(org + vec2f(7.0 * w, 0.0), sc, u.ext2.z));
  c = mix(c, vec3f(1.0, 0.55, 0.12), txt);
  return c;
}
