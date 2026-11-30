const pptxgen = require("pptxgenjs");
const React = require("react");
const RDS = require("react-dom/server");
const sharp = require("sharp");
const fa = require("react-icons/fa");
const path = require("path");
const { applyTheme } = require(process.env.SKILL + "/scripts/apply_theme.js") // SKILL = pasta da skill pptx;

const OUT = process.argv[2];
const THEME = {
  name: "NOISQUETA Underground",
  headFontFace: "Arial",
  bodyFontFace: "Arial",
  colors: {
    dk1: "0B0B0C", lt1: "EDEAE4", dk2: "1A1A1D", lt2: "8C8A86",
    accent1: "E8341C", accent2: "FFB020", accent3: "3DDC84", accent4: "2B2B30",
    accent5: "B8B4AC", accent6: "6E1A10", hlink: "FFB020", folHlink: "B8B4AC",
  },
};
const H = THEME.colors;

async function icon(Comp, color, size = 256) {
  const svg = RDS.renderToStaticMarkup(React.createElement(Comp, { color: "#" + color, size }));
  const buf = await sharp(Buffer.from(svg)).png().toBuffer();
  return "image/png;base64," + buf.toString("base64");
}

(async () => {
  const pres = new pptxgen();
  pres.layout = "LAYOUT_16x9"; // 10 x 5.625
  pres.theme = { headFontFace: THEME.headFontFace, bodyFontFace: THEME.bodyFontFace };
  pres.title = "NOISQUETA";
  const C = pres.SchemeColor;

  pres.defineSlideMaster({
    title: "DARK",
    background: { color: C.text1 },
    objects: [{ text: { text: "NQT", options: { x: 0.5, y: 5.2, w: 2, h: 0.3, fontSize: 10, bold: true, color: C.background2, charSpacing: 6, margin: 0 } } }],
    slideNumber: { x: 9.1, y: 5.2, w: 0.4, h: 0.3, fontSize: 10, color: C.background2, align: "right" },
    placeholders: [],
  });
  pres.defineSlideMaster({
    title: "CONTENT",
    background: { color: C.text1 },
    objects: [
      { text: { text: "NQT", options: { x: 0.5, y: 5.2, w: 2, h: 0.3, fontSize: 10, bold: true, color: C.background2, charSpacing: 6, margin: 0 } } },
      { placeholder: { options: { name: "kicker", type: "body", x: 0.5, y: 0.35, w: 9, h: 0.3, fontSize: 11, bold: true, color: C.accent1, charSpacing: 4, margin: 0 }, text: "" } },
      { placeholder: { options: { name: "title", type: "title", x: 0.5, y: 0.65, w: 9, h: 0.75, fontSize: 26, bold: true, color: C.background1, margin: 0, valign: "top", align: "left" }, text: "" } },
    ],
    slideNumber: { x: 9.1, y: 5.2, w: 0.4, h: 0.3, fontSize: 10, color: C.background2, align: "right" },
  });

  const T = (s, txt, o) => s.addText(txt, Object.assign({ isTextBox: true, margin: 0, fontSize: 14, color: C.background1, valign: "top" }, o));
  const card = (s, x, y, w, h, name) => s.addShape(pres.shapes.ROUNDED_RECTANGLE, { x, y, w, h, rectRadius: 0.08, fill: { color: C.text2 }, line: { color: C.accent4, width: 0.75 }, objectName: name });
  const content = (sec, kicker, title) => {
    const s = pres.addSlide({ masterName: "CONTENT", sectionTitle: sec });
    s.addText(kicker, { placeholder: "kicker" });
    s.addText(title, { placeholder: "title" });
    return s;
  };

  const I = {
    plug: await icon(fa.FaPlug, H.accent1), wave: await icon(fa.FaWaveSquare, H.accent1), tv: await icon(fa.FaTv, H.accent1),
    money: await icon(fa.FaMoneyBillWave, H.accent1), user: await icon(fa.FaUserSlash, H.accent1), clock: await icon(fa.FaClock, H.accent1),
    head: await icon(fa.FaHeadphones, H.accent2), bolt: await icon(fa.FaBolt, H.accent2), sliders: await icon(fa.FaSlidersH, H.accent2),
    rec: await icon(fa.FaVideo, H.accent2), share: await icon(fa.FaShareAlt, H.accent2), users: await icon(fa.FaUsers, H.accent2),
    shield: await icon(fa.FaShieldAlt, H.accent3), laptop: await icon(fa.FaLaptop, H.accent2), link: await icon(fa.FaLink, H.accent2),
    discord: await icon(fa.FaDiscord, H.accent2), search: await icon(fa.FaSearch, H.accent2), star: await icon(fa.FaStar, H.accent2),
  };

  // 1. capa
  pres.addSection({ title: "Abertura" });
  let s = pres.addSlide({ masterName: "DARK", sectionTitle: "Abertura" });
  T(s, "VJ AUTOMÁTICO PARA DJs INDEPENDENTES", { x: 0.5, y: 1.1, w: 9, h: 0.35, fontSize: 13, bold: true, color: C.accent1, charSpacing: 5 });
  T(s, "NOISQUETA", { x: 0.5, y: 1.5, w: 9, h: 1.4, fontSize: 72, bold: true, charSpacing: 8 });
  T(s, "Você mixa. A NQT faz o show.", { x: 0.5, y: 3.0, w: 9, h: 0.6, fontSize: 26, italic: true, color: C.accent2 });
  T(s, "Visuais de pista para quem tem uma controladora, um notebook e uma TV.", { x: 0.5, y: 3.7, w: 9, h: 0.5, fontSize: 16, color: C.accent5 });
  s.addNotes("Abrir com o set rodando ao vivo no projetor atrás de você. A NOISQUETA (NQT) é um VJ automático: a música dirige o visual.");

  // 2. problema
  pres.addSection({ title: "Problema" });
  s = content("Problema", "O PROBLEMA", "O DJ pequeno toca no escuro");
  [[I.money, "Sem orçamento", "Contratar um VJ custa mais que o cachê inteiro de uma festa pequena."],
   [I.user, "Sem VJ do lado", "Mixar e operar visuais ao mesmo tempo não dá: a pista sente."],
   [I.clock, "Software difícil", "As ferramentas profissionais foram feitas para quem opera visual, não para quem toca."]]
    .forEach(([ic, h, b], i) => {
      const x = 0.5 + i * 3.05;
      card(s, x, 1.75, 2.85, 3.1, "card" + i);
      s.addImage({ data: ic, x: x + 0.3, y: 2.05, w: 0.55, h: 0.55 });
      T(s, h, { x: x + 0.3, y: 2.85, w: 2.3, h: 0.45, fontSize: 18, bold: true });
      T(s, b, { x: x + 0.3, y: 3.35, w: 2.3, h: 1.3, fontSize: 14, color: C.accent5 });
    });
  s.addNotes("Todo DJ que toca em festa pequena conhece: TV ligada mostrando nada, ou um visualizador genérico de screensaver.");

  // 3. solução
  pres.addSection({ title: "Produto" });
  s = content("Produto", "A SOLUÇÃO", "A música dirige a imagem");
  const flow = [["Rekordbox", "você toca como sempre"], ["NQT escuta", "grave, kick, build-up, drop"], ["Projetor", "visual em tela cheia"]];
  flow.forEach(([h, b], i) => {
    const x = 0.5 + i * 3.15;
    s.addShape(pres.shapes.ROUNDED_RECTANGLE, { x, y: 1.9, w: 2.6, h: 1.5, rectRadius: 0.1, fill: { color: i === 1 ? C.accent1 : C.text2 }, line: { color: C.accent4, width: 0.75 }, objectName: "etapa" + i });
    T(s, h, { x: x + 0.2, y: 2.15, w: 2.2, h: 0.5, fontSize: 22, bold: true, color: i === 1 ? C.text1 : C.background1, align: "center" });
    T(s, b, { x: x + 0.2, y: 2.7, w: 2.2, h: 0.5, fontSize: 14, color: i === 1 ? C.text1 : C.accent5, align: "center" });
    if (i < 2) s.addShape(pres.shapes.RIGHT_ARROW, { x: x + 2.68, y: 2.5, w: 0.4, h: 0.3, fill: { color: C.accent2 }, line: { type: "none" }, objectName: "seta" + i });
  });
  T(s, "Não é um visualizador que aumenta e diminui com o volume. A NQT entende a estrutura da música e muda a composição na hora certa — o DJ só mixa.", { x: 0.5, y: 3.85, w: 9, h: 0.9, fontSize: 16, color: C.accent5 });

  // 4. 1 minuto
  s = content("Produto", "PLUG AND PLAY", "Do zip à pista em menos de um minuto");
  [["1", "Abra a NQT", "Sem instalar nada, sem cabo virtual, sem OBS."],
   ["2", "Áudio automático", "Ele acha sozinho a saída onde o Rekordbox toca."],
   ["3", "Controladora reconhecida", "A DDJ-FLX4 vira sua mesa de VJ na hora."],
   ["4", "Projetor no HDMI", "A tela cheia vai sozinha para a TV ou o projetor."]]
    .forEach(([n, h, b], i) => {
      const y = 1.65 + i * 0.85;
      s.addShape(pres.shapes.OVAL, { x: 0.5, y, w: 0.6, h: 0.6, fill: { color: C.accent1 }, line: { type: "none" }, objectName: "num" + n });
      T(s, n, { x: 0.5, y: y + 0.08, w: 0.6, h: 0.45, fontSize: 20, bold: true, color: C.text1, align: "center" });
      T(s, h, { x: 1.35, y: y + 0.02, w: 3.5, h: 0.35, fontSize: 18, bold: true });
      T(s, b, { x: 4.9, y: y + 0.05, w: 4.6, h: 0.5, fontSize: 14, color: C.accent5 });
    });

  // 5. entende a música
  s = content("Produto", "INTELIGÊNCIA MUSICAL", "Ele sente o build-up antes da pista");
  [[I.wave, "Grave, médio, agudo e caixa", "Cada faixa de frequência comanda cor, forma e movimento."],
   [I.bolt, "Build-up e drop", "A tensão acumula no breakdown e explode quando o grave volta."],
   [I.link, "Ableton Link", "Transições caem no tempo 1 do compasso, trocas na virada da frase."],
   [I.sliders, "Estilo do set", "Dark ou colorido, hipnótico ou frenético: você escolhe o clima."]]
    .forEach(([ic, h, b], i) => {
      const x = 0.5 + (i % 2) * 4.6, y = 1.7 + Math.floor(i / 2) * 1.6;
      card(s, x, y, 4.4, 1.4, "musica" + i);
      s.addImage({ data: ic, x: x + 0.25, y: y + 0.3, w: 0.5, h: 0.5 });
      T(s, h, { x: x + 1.0, y: y + 0.22, w: 3.2, h: 0.4, fontSize: 17, bold: true });
      T(s, b, { x: x + 1.0, y: y + 0.65, w: 3.2, h: 0.65, fontSize: 14, color: C.accent5 });
    });

  // 6. estética
  pres.addSection({ title: "Estética" });
  s = content("Estética", "IDENTIDADE", "Feito no galpão, não no screensaver");
  const temas = [["Xerox", "duotone de fotocópia com grão", "E8341C"], ["like simas", "olho de peixe em mapa de calor", "FF7A1A"],
    ["Analógico", "P&B granulado, parede de TVs", "B8B4AC"], ["Psicodélico", "ondas líquidas e RGB", "B04CFF"],
    ["Pressão", "membrana de sound system", "FFB020"], ["Retícula", "offset, halftone e moiré", "EDEAE4"],
    ["Fósforo", "CRT e osciloscópio", "3DDC84"], ["Subsolo", "tubos de LED na fumaça", "4FA3FF"]];
  temas.forEach(([n, d, col], i) => {
    const x = 0.5 + (i % 4) * 2.3, y = 1.65 + Math.floor(i / 4) * 1.65;
    s.addShape(pres.shapes.ROUNDED_RECTANGLE, { x, y, w: 2.1, h: 1.45, rectRadius: 0.08, fill: { color: C.text2 }, line: { color: col, width: 1.5 }, objectName: "tema" + i });
    s.addShape(pres.shapes.OVAL, { x: x + 0.2, y: y + 0.22, w: 0.3, h: 0.3, fill: { color: col }, line: { type: "none" }, objectName: "cor" + i });
    T(s, n, { x: x + 0.2, y: y + 0.62, w: 1.8, h: 0.35, fontSize: 16, bold: true });
    T(s, d, { x: x + 0.2, y: y + 0.95, w: 1.8, h: 0.45, fontSize: 11, color: C.accent5 });
  });
  T(s, "Xerox, pixo, CRT, fotografia analógica, cultura sound system — cada tema tem sua própria física.", { x: 0.5, y: 4.95, w: 8.3, h: 0.25, fontSize: 11, italic: true, color: C.background2 });

  // 7. controladora
  s = content("Estética", "SUA CONTROLADORA", "A FLX4 também é sua mesa de VJ");
  card(s, 0.5, 1.65, 4.3, 3.2, "flx");
  s.addImage({ data: I.head, x: 0.8, y: 1.95, w: 0.6, h: 0.6 });
  T(s, "Nada para aprender", { x: 0.8, y: 2.75, w: 3.8, h: 0.4, fontSize: 20, bold: true });
  T(s, "Os mesmos movimentos da mixagem mexem no visual. Sem MIDI, sem mapeamento, sem segunda tela.", { x: 0.8, y: 3.25, w: 3.7, h: 1.3, fontSize: 15, color: C.accent5 });
  const ctl = [["Crossfader", "mistura dois temas"], ["EQ e filtros", "cor e textura"], ["Beat FX", "strobo, stutter, blackout"], ["Jog / backspin", "entorta a imagem"], ["Pads Sampler", "trocam a mídia"]];
  ctl.forEach(([h, b], i) => {
    const y = 1.7 + i * 0.63;
    T(s, h, { x: 5.2, y, w: 1.9, h: 0.4, fontSize: 16, bold: true, color: C.accent2 });
    T(s, b, { x: 7.1, y: y + 0.02, w: 2.4, h: 0.4, fontSize: 14, color: C.background1 });
  });

  // 8. números
  pres.addSection({ title: "Desempenho" });
  s = content("Desempenho", "LEVE DE VERDADE", "Feito para o notebook que você já tem");
  [["~20 ms", "do som até a imagem"], ["144 fps", "a 1080p num notebook gamer"], ["100%", "offline durante o set"], ["0", "cabos virtuais ou OBS"]]
    .forEach(([n, l], i) => {
      const x = 0.5 + i * 2.3;
      T(s, n, { x, y: 1.9, w: 2.2, h: 1.0, fontSize: 44, bold: true, color: i === 0 ? C.accent1 : C.background1 });
      T(s, l, { x, y: 2.95, w: 2.0, h: 0.6, fontSize: 14, color: C.accent5 });
    });
  s.addImage({ data: I.laptop, x: 0.5, y: 3.95, w: 0.45, h: 0.45 });
  T(s, "Modo Lite para vídeo integrado: 720p ou 1080p a 60 fps estáveis, sem roubar processador do Rekordbox.", { x: 1.15, y: 3.97, w: 8.3, h: 0.6, fontSize: 15 });

  // 9. segurança
  s = content("Desempenho", "SEGURANÇA VISUAL", "Impacto sem machucar ninguém na pista");
  card(s, 0.5, 1.7, 9, 2.0, "seg");
  s.addImage({ data: I.shield, x: 0.85, y: 2.15, w: 0.9, h: 0.9 });
  T(s, "Limitador de flash em todo o resultado final", { x: 2.1, y: 2.0, w: 7.1, h: 0.45, fontSize: 20, bold: true });
  T(s, "Controla a frequência de flashes, a área clara e o vermelho saturado — inclusive de vídeos importados. Strobo nunca passa de 8 Hz. Safe Mode e Panic a um toque.", { x: 2.1, y: 2.5, w: 7.1, h: 1.0, fontSize: 15, color: C.accent5 });
  T(s, "O impacto vem de deformação, ruptura e movimento — não de piscar a tela. Segurança nunca é um recurso pago.", { x: 0.5, y: 4.0, w: 9, h: 0.7, fontSize: 15 });

  // 10. grave e poste
  pres.addSection({ title: "Crescimento" });
  s = content("Crescimento", "GRAVE. POSTE. CRESÇA.", "Seu set vira conteúdo de festa grande");
  [[I.rec, "Gravação do set", "Visual + som do master num MP4, direto da placa de vídeo."],
   [I.share, "Pronto para rede social", "Vertical 9:16 e cortes do melhor drop para Reels, TikTok e Shorts."],
   [I.star, "Seu nome em destaque", "Logo e nome da festa por cima do visual. Sem marca-d'água."]]
    .forEach(([ic, h, b], i) => {
      const y = 1.65 + i * 1.08;
      s.addShape(pres.shapes.OVAL, { x: 0.5, y, w: 0.8, h: 0.8, fill: { color: C.text2 }, line: { color: C.accent2, width: 1 }, objectName: "ic" + i });
      s.addImage({ data: ic, x: 0.68, y: y + 0.18, w: 0.44, h: 0.44 });
      T(s, h, { x: 1.6, y: y + 0.05, w: 7.9, h: 0.4, fontSize: 18, bold: true });
      T(s, b, { x: 1.6, y: y + 0.45, w: 7.9, h: 0.4, fontSize: 14, color: C.accent5 });
    });

  // 11. comunidade
  s = content("Crescimento", "COMUNIDADE", "Descoberto por afinidade, não por seguidores");
  [[I.discord, "Comunidade NQT", "Canais por gênero, sets gravados, troca de presets e mapeamentos."],
   [I.search, "DJs parecidos com você", "Quem toca o que você toca, na sua cidade — sem algoritmo de seguidores."],
   [I.users, "Escalação para festas", "Coletivos pequenos acham DJs novos; DJs se juntam para fazer festa."]]
    .forEach(([ic, h, b], i) => {
      const x = 0.5 + i * 3.05;
      card(s, x, 1.7, 2.85, 2.7, "com" + i);
      s.addImage({ data: ic, x: x + 0.3, y: 1.95, w: 0.55, h: 0.55 });
      T(s, h, { x: x + 0.3, y: 2.7, w: 2.35, h: 0.6, fontSize: 17, bold: true });
      T(s, b, { x: x + 0.3, y: 3.3, w: 2.35, h: 1.0, fontSize: 13, color: C.accent5 });
    });
  T(s, "Tudo opcional: sua coleção nunca sai do computador sem você escolher.", { x: 0.5, y: 4.65, w: 9, h: 0.3, fontSize: 12, italic: true, color: C.background2 });

  // 12. comparação
  s = content("Crescimento", "POR QUE A NQT", "Feito para quem toca, não para quem opera");
  const rows = [
    ["", "Softwares de VJ profissionais", "NQT"],
    ["Quem opera", "Um VJ dedicado", "O próprio DJ, mixando"],
    ["Configuração", "Horas de mapeamento", "Menos de um minuto"],
    ["Controladora", "Mapear MIDI na mão", "FLX4 reconhecida sozinha"],
    ["Hardware", "Placa de vídeo forte", "Notebook comum"],
    ["Preço", "Licenças caras", "Preço de uma cerveja"],
  ];
  s.addTable(rows.map((r, ri) => r.map((c, ci) => ({ text: c, options: {
    bold: ri === 0 || ci === 0, fontSize: 14,
    color: ri === 0 ? (ci === 2 ? C.text1 : C.accent5) : ci === 2 ? C.accent2 : C.background1,
    fill: { color: ri === 0 && ci === 2 ? C.accent1 : ri % 2 ? C.text2 : C.text1 },
  } }))), { x: 0.5, y: 1.65, w: 9, colW: [2.2, 3.4, 3.4], rowH: 0.48, border: { type: "solid", color: H.accent4, pt: 0.75 }, valign: "middle" });

  // 13. preço
  pres.addSection({ title: "Oferta" });
  s = content("Oferta", "PREÇO JUSTO", "Todo DJ merece um show visual");
  const planos = [["Gratuito", "R$ 0", "Temas essenciais, reatividade, projeção e segurança. Sem marca-d'água.", false],
    ["Founders Edition", "R$ 29,90", "Pagamento único, acesso vitalício e uso comercial. Só os primeiros 200.", true],
    ["Pro", "R$ 9,90", "Por mês, ou R$ 79,90 por ano. Todos os temas, comunidade e descoberta.", false]];
  planos.forEach(([n, p, d, hi], i) => {
    const x = 0.5 + i * 3.05;
    s.addShape(pres.shapes.ROUNDED_RECTANGLE, { x, y: 1.65, w: 2.85, h: 3.2, rectRadius: 0.08, fill: { color: hi ? C.accent1 : C.text2 }, line: { color: hi ? C.accent1 : C.accent4, width: 1 }, objectName: "plano" + i });
    T(s, n, { x: x + 0.25, y: 1.9, w: 2.35, h: 0.4, fontSize: 18, bold: true, color: hi ? C.text1 : C.background1 });
    T(s, p, { x: x + 0.25, y: 2.4, w: 2.35, h: 0.7, fontSize: 30, bold: true, color: hi ? C.text1 : C.accent2 });
    T(s, d, { x: x + 0.25, y: 3.25, w: 2.35, h: 1.4, fontSize: 14, color: hi ? C.text1 : C.accent5 });
  });

  // 14. fechamento
  s = pres.addSlide({ masterName: "DARK", sectionTitle: "Oferta" });
  T(s, "DO UNDERGROUND,", { x: 0.5, y: 1.3, w: 9, h: 0.9, fontSize: 48, bold: true });
  T(s, "PARA O UNDERGROUND.", { x: 0.5, y: 2.1, w: 9, h: 0.9, fontSize: 48, bold: true, color: C.accent1 });
  T(s, "Baixe a NOISQUETA, ligue a controladora e toque o seu próximo set com show visual.", { x: 0.5, y: 3.25, w: 8, h: 0.5, fontSize: 17, color: C.accent5 });
  T(s, "noisqueta.io  ·  noisqueta.com.br  ·  @noisqueta", { x: 0.5, y: 4.0, w: 8, h: 0.4, fontSize: 16, bold: true, color: C.accent2 });
  s.addNotes("Endereços ilustrativos: trocar pelos reais antes de divulgar.");

  await pres.writeFile({ fileName: OUT });
  await applyTheme(OUT, THEME);
  console.log("ok", OUT);
})().catch((e) => { console.error(e); process.exit(1); });
