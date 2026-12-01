<p align="center">
  <img src="crates/pulso/assets/icone-256.png" width="120" alt="Escudo NQT">
</p>

<h1 align="center">NOISQUETA (NQT)</h1>

<p align="center"><b>Câmeras e visuais para o seu set de DJ virar conteúdo.</b><br>
Você toca. O NOISQUETA filma, corta no tempo da música, põe o visual por cima e entrega os cortes prontos para postar.</p>

<p align="center">
  <a href="https://github.com/stxch/noisqueta/releases/latest"><b>⬇ Baixar para Windows</b></a> ·
  <a href="#como-usar">Como usar</a> ·
  <a href="#deixe-do-seu-jeito">Personalizar</a> ·
  <a href="#compilar">Compilar</a> ·
  <a href="#licença">Licença</a>
</p>

---

## O que ele faz

- **Direção de câmeras no tempo da música.** Webcam do notebook e celulares (pela rede Wi-Fi, sem app) viram câmeras com papel: *Principal*, *Controladora*, *Público*, *Secundária*. Os cortes caem sempre no tempo 1: com calma no groove, aproximando na controladora no build-up e abrindo no público no drop. Você decide quem entra em cada momento.
- **Escuta o seu set de verdade.** Acha sozinho a saída de áudio onde o Rekordbox está tocando, detecta kick, caixa, build-up e drop, e sincroniza pelo **Ableton Link** do Rekordbox.
- **Conversa com a controladora.** Pioneer **DDJ-FLX4** reconhecida na hora: os efeitos visuais seguem os Beat FX, Pad FX (inclusive Release FX) e Sound Color FX que você usa no Rekordbox. O knob MIC LEVEL escolhe o efeito.
- **Grava o set pronto para postar.** Vídeo + áudio do master em MP4, faixas separadas para ajustar no editor, **até 3 cortes verticais 9:16 dos drops** e uma legenda com hashtags, tudo numa pasta por gravação.
- **Visual por cima.** 16 temas (família Câmera: Visão Noturna, Espelho 360, VHS, Cybershot, Found Footage, Recorte; e Xerox, like simas, Analógico, Psicodélico, Pressão, Retícula, Fósforo, Subsolo, Estilhaço, Sangria), 12 transições, estilo do set (dark ↔ colorido, paletas, intensidade), blocos do set e o seu logo no canto.
- **Seguro para a pista.** Limitador de flash (no máximo 3 por segundo, 2 no Safe Mode), strobo nunca acima de 8 Hz, blackout e botão de pânico.
- **Leve ao lado do Rekordbox.** 60 fps por padrão, painel quase parado quando está atrás de outra janela; ~10% de um núcleo do processador numa RTX 3050. Modo Lite para vídeo integrado Intel.
- **Atualiza sozinho.** Ao abrir, procura versão nova aqui nos Releases, baixa em segundo plano e instala quando você fecha o app (nunca no meio do set).

## Instalar

1. Baixe o **`NOISQUETA-Setup-<versão>.exe`** em [Releases](https://github.com/stxch/noisqueta/releases/latest).
2. Rode. Instala só para o seu usuário, sem pedir administrador.
3. Se aparecer *"O Windows protegeu o computador"*: **Mais informações → Executar assim mesmo** (o programa ainda não é assinado).
4. Se o firewall perguntar, libere para **rede privada** (Ableton Link e câmera do celular).

Prefere sem instalar? Baixe o `NOISQUETA-windows.zip`, extraia e abra o `NOISQUETA.exe` (esse não se atualiza sozinho).

**Precisa:** Windows 10 ou 11 (64 bits) e uma placa de vídeo com DirectX 12. Com NVIDIA, a gravação usa o NVENC e quase não pesa; Intel (QuickSync) e AMD (AMF) também funcionam.

## Como usar

1. **Áudio.** No Rekordbox: *Preferências → Áudio → PC MASTER OUT* ligado. O NOISQUETA acha sozinho onde o Rekordbox está tocando ("Rekordbox tocando em …"). A linha *sinal X%* tem que se mexer com a música. Sem Rekordbox, qualquer som do PC serve para testar.
2. **Câmeras** (aba *Câmeras*). Adicione a webcam e/ou ligue a câmera do celular: aparece um QR; leia com a câmera do celular na mesma rede Wi-Fi e aceite o aviso de certificado (é o seu próprio PC). Dê um papel para cada câmera.
3. **Projetor** (opcional). HDMI e Windows em *Estender* (Windows + P). A tela cheia vai sozinha para o projetor; o painel fica no notebook.
   **Sem projetor** (o comum): a saída vira uma **miniatura flutuante** sempre por cima, para deixar num canto do Rekordbox (arraste clicando nela), ou fica **escondida** e tudo roda em segundo plano, inclusive a gravação. Escolha em *Sistema → Saída*.
   **Preview no celular:** com a câmera do celular ligada, abra o link de preview mostrado na aba *Câmeras* (`https://<ip>:47800/ver?k=…`; a senha vem junto, quem não tem o link não vê nem manda imagem) (o endereço aparece na aba *Câmeras*) em qualquer celular na mesma rede e use como monitor.
4. **REC.** Botão vermelho no topo. Ao parar, a pasta da gravação em `Vídeos\NOISQUETA` tem o vídeo completo, os cortes 9:16 e a legenda.

### Atalhos

| Tecla | Ação |
|---|---|
| C | Cortar para a próxima câmera |
| T | Travar: nada muda sozinho (o visual continua reagindo) |
| G | Phrase Sync: aperte no tempo 1 da frase |
| M | Marcar o momento (gravando): vira um corte 9:16 depois do set |
| B | Blackout |
| P | Pânico: tela escura, Safe Mode, tudo travado |
| N | Próximo bloco do set |
| 1–9, 0 | Temas (Shift = corte seco) |
| ← → / espaço | Mídia anterior / próxima |
| W | Webcam como mídia · K caleidoscópio |
| F / Esc | Tela cheia no projetor / sair · H esconder o painel |

## Deixe do seu jeito

- **Quem entra quando** (aba *Câmeras*): uma tabela papel × momento (groove, build-up, drop, breakdown). Exemplo: público só no drop, controladora só no build-up. O controle *ritmo dos cortes* deixa mais calmo ou mais picotado.
- **A câmera Principal nunca gira** (é o foco do vídeo). Para deixar as outras girarem com os efeitos, marque *câmeras não principais podem girar*.
- **Cada câmera do seu jeito:** lente própria (olho de peixe, câmera 360 "planetinha" ou espelho convexo de ônibus) com a intensidade numa barra, e um tema próprio que entra junto com o corte.
- **Dinamismo:** cada corte entra com um impulso de zoom e a imagem se move devagar até o próximo. Barra *dinamismo* (0 = corte seco e imagem parada).
- **Brilho e ambiente** (aba *Visual*): no automático, a luz do lugar é lida pelas câmeras (pista escura tira o excesso de brilho; lugar claro sobe brilho, contraste e cor) e a exposição da câmera é corrigida sozinha. Brilho, contraste, saturação e gama à mão.
- **Intensidade:** *Estilo do set* (clima, paleta, velocidade, intensidade, densidade, flash) e *força dos efeitos* em *Pads e FX*.
- **Efeitos:** marque em cada pad o mesmo efeito que está no Rekordbox; o MIC LEVEL da FLX4 escolhe o Beat FX visual; o knob CFX segue o Sound Color FX escolhido.
- **Gênero:** perfis de minimal, deeptech, UKG, dubstep/140, grime, jungle, DnB, liquid, techno, hard techno e funk/baile ajustam o peso do kick, o swing e o ritmo dos cortes. Com a playlist do Rekordbox importada, o perfil segue o gênero de cada faixa.
- **Seu logo:** aba *Visual → Logo na tela* (escudo NQT ou o seu PNG com fundo transparente).

### Perfis e códigos para compartilhar

Na aba *Ao vivo → Meu perfil*:

- **Salvar perfil** guarda tema, ajustes, estilo, efeitos dos pads, plano das câmeras, blocos e transições com um nome. Áudio, telas e webcams ficam de fora (são da máquina).
- **Copiar código do meu jeito** gera um texto `NQT1:…`. Cole no Discord ou no WhatsApp; quem recebe cola em *Usar* e fica com o seu jeito.
- Presets de um tema também viram código (`NQT1P:…`): botão direito no preset → *Copiar código*.

## Desempenho (notebook sem placa de vídeo dedicada)

O NOISQUETA foi feito para gravar o set completo no mesmo notebook que roda o Rekordbox:

- **Perfil escolhido sozinho** na primeira abertura, por um teste de 2–3 s da placa de vídeo: *Economy* (vídeo integrado: render a 67%, 30 fps, grava 720p30, webcams 540p), *Balanced* ou *Performance* (placa dedicada). Dá para trocar em *Sistema → Saída*.
- **A gravação manda no ritmo:** gravando sem projetor, o visual roda no fps da gravação.
- **Resolução automática:** se a placa não dá conta, a resolução interna do visual desce sozinha (até 50%) e volta quando sobra folga. O arquivo gravado não muda de tamanho.
- **Performance Guard:** no limite, corta primeiro o que é secundário (preview, movimento de câmera, transições) para não perder quadros da gravação nem atrapalhar o Rekordbox. Se a gravação escolhida não cabe na máquina, avisa para usar um perfil menor.
- **Webcam leve:** a imagem chega em NV12 e a cor é convertida na placa de vídeo, sem pesar o processador.
- **Codificador de vídeo testado de verdade** na primeira abertura (NVENC, QuickSync, AMF, Windows, processador), e aviso antes de o disco encher.

Medido numa Intel UHD (vídeo integrado), perfil Economy, câmera do celular e gravação 720p30: ~3,6 ms de placa de vídeo por quadro, 30 fps cravados, nenhum quadro perdido.

Para medir a sua máquina e mandar para a gente:

```powershell
& "$env:LOCALAPPDATA\Programs\NOISQUETA\NOISQUETA.exe" --bench 60 --cenario meu_pc
```

O CSV fica em `%APPDATA%\NOISQUETA\bench\`.

## Atualizações

Ao abrir, o app consulta `github.com/stxch/noisqueta/releases/latest`. Se houver versão mais nova, baixa o instalador em segundo plano e mostra na aba *Sistema → Atualização*. A instalação acontece **quando você fecha o app**, em silêncio; ou na hora, pelo botão *Reiniciar e atualizar agora*. Para desligar: desmarque *procurar atualização ao abrir* (ou `NOISQUETA_UPDATE=0`).

## Problemas comuns

| Sintoma | O que fazer |
|---|---|
| "Rekordbox aberto, mas sem saída no Windows" | Ligue o PC MASTER OUT no Rekordbox. |
| *sinal 0%* com música tocando | Escolha a saída à mão em *Fonte de áudio*, ou toque algo pelo alto-falante do PC para testar. |
| Celular não abre a página | Mesma rede Wi-Fi do PC; firewall liberado para rede privada; aceite o aviso de certificado. |
| Projetor não pega | Windows + P → Estender. A saída volta sozinha quando o HDMI reconecta. |
| Gravação travada / app fechou gravando | Abra o app: aparece *Recuperar* para gerar o MP4 do que foi gravado. |
| Notebook sem placa de vídeo dedicada | *Modo Lite* na aba *Sistema* (qualidade média, 60 fps). |

Para pedir ajuda, mande o `noisqueta.log`: Windows + R → `%APPDATA%\NOISQUETA`.

## Compilar

```powershell
# Rust (stable, MSVC) + Visual Studio 2022 Build Tools (C++)
winget install Rustlang.Rustup Microsoft.VisualStudio.2022.BuildTools
# Ableton Link precisa de CMake (vem com o Build Tools) e libclang
winget install LLVM.LLVM
# ffmpeg para vídeo, webcam e gravação (ao lado do exe ou no PATH)
winget install Gyan.FFmpeg

cargo run -p pulso --release          # abre o app
cargo test --workspace                # testes
cargo build -p pulso --release --no-default-features   # sem Ableton Link
```

Os binários vão para `C:/dev/pulso-target` (fora de pastas sincronizadas; veja `.cargo/config.toml`). Para gerar o pacote e o instalador (Inno Setup 6 + ffmpeg LGPL em `C:\dev\ffmpeg-lgpl`):

```powershell
powershell -ExecutionPolicy Bypass -File tools\empacotar.ps1
```

### Publicar uma versão

1. Suba a versão em `Cargo.toml` (`[workspace.package] version`, ex.: `0.1.1-alpha`).
2. `tools\empacotar.ps1` gera `NOISQUETA-Setup-<versão>.exe` e o zip em `C:\dev\pulso-dist`.
3. `gh release create v<versão> C:\dev\pulso-dist\NOISQUETA-Setup-<versão>.exe C:\dev\pulso-dist\NOISQUETA-windows.zip --title "NOISQUETA <versão>" --notes "..."`

Os apps instalados acham a versão nova na próxima abertura.

## Como é por dentro

Rust, Windows, sem engine de jogo. Tudo roda num processo; a GPU faz o visual, a gravação e a segurança no mesmo quadro.

| Crate | O que faz |
|---|---|
| `pulso-core` | Temas, parâmetros, transições, direção de câmeras, efeitos do Rekordbox, perfis de gênero, playlist do Rekordbox (XML), perfis e códigos de compartilhamento. Sem dependência de GPU, todo testado. |
| `pulso-audio` | Captura por WASAPI loopback (cpal), análise no estilo do `AnalyserNode` do navegador, kick rápido amostra a amostra (~7 ms), build-up/drop, detecção do Rekordbox pela sessão de áudio do Windows, análise offline de energia e tom. |
| `pulso-midi` | DDJ-FLX4 (midir): mapa dos 75 controles, estado dos decks/mixer, efeitos visuais dos FX do Rekordbox. |
| `pulso-link` | Ableton Link (`rusty_link`): BPM e fase da batida do Rekordbox. |
| `pulso-render` | wgpu 27 (DX12): shaders WGSL dos temas, feedback, transições, passe final, limitador de flash em compute shader, logo por cima, conversão NV12 para gravação. |
| `pulso-media` | Imagens, GIFs, vídeos e webcam pelo ffmpeg em subprocesso. |
| `pulso-cam` | Câmeras do set: webcams e o servidor HTTPS local da câmera do celular (página web + QR, certificado próprio). |
| `pulso` | O app: janelas (winit), painel (egui), saída para projetor, gravação (NVENC/QuickSync/AMF/Media Foundation), cortes 9:16, atualização automática. |

`index.html` é a versão web original (WebGL), mantida como referência dos 4 primeiros temas.

## Contribuir

Ideias, temas e mapas de outras controladoras são bem-vindos: abra uma *issue* ou um *pull request*. Antes de mandar código, rode `cargo test --workspace`. Temas novos ficam em `crates/pulso-render/src/shaders/<tema>.wgsl` e são registrados em `pulso-core/src/themes.rs`.

## Licença

Código sob **GPL-3.0 ou posterior** ([LICENSE.md](LICENSE.md)): use, estude, modifique e repasse, mantendo o código aberto. Usa o Ableton Link (GPL-2.0+) e é distribuído com o ffmpeg em build LGPL. Componentes de terceiros: [AVISOS-DE-TERCEIROS.md](AVISOS-DE-TERCEIROS.md).

O nome NOISQUETA e o escudo NQT são a identidade visual do coletivo e não fazem parte da licença do código.
