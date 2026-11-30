# NOISQUETA (NQT)

Visuais reativos para sets de DJ: grave, médio, agudo e caixa comandando cor, forma e movimento, com a Pioneer DDJ-FLX4, o Ableton Link do Rekordbox, saída para projetor e gravação do set.

App nativo para Windows (Rust + wgpu). A versão web original continua em `index.html`.

## Rodar

```powershell
cd "C:\Users\enzos\OneDrive\Área de Trabalho\pulso\pulso"
cargo run -p pulso --release
```

O executável fica em `C:\dev\pulso-target\release\pulso.exe`. Arquivos passados na linha de comando (ou arrastados em cima do exe) entram na lista de mídias.

**Precisa estar instalado:** Rust (rustup), Visual Studio Build Tools com C++, LLVM (para o Ableton Link) e ffmpeg (vídeo, webcam e gravação). Os quatro foram instalados por `winget` neste notebook.

## Checklist do set

1. **Rekordbox** (modo Performance): PC MASTER OUT ligado, saindo no alto-falante do fifine; botão **LINK** ligado.
2. **Windows:** projetor no HDMI em modo **Estender** (Win+P).
3. **Pulso:**
   - *Fonte de áudio*: **Automático** (o padrão) acha sozinho a saída onde o Rekordbox está tocando e mostra "Rekordbox tocando em …". A linha "sinal X%" tem que se mexer com a música. Na barra de estado, o chip REKORDBOX aceso quer dizer que o som vem dele.
   - *Sincronia*: deve mostrar "1 app na sessão" e o BPM do Rekordbox.
   - *DDJ-FLX4*: "reconhecida". "Ver mapa da FLX4" mostra cada controle acendendo.
   - *Saída*: a tela cheia vai sozinha para o projetor. O painel fica no notebook.
4. **REC** (topo do painel) grava o visual + o áudio do master em `Vídeos\NOISQUETA`.

## Atalhos

| Tecla | Ação |
|---|---|
| 1–9, 0 | Temas (5–0: família Câmera) (com transição; Shift = corte seco) |
| ← → / espaço | Mídia anterior / próxima |
| W | Webcam |
| K | Caleidoscópio liga/desliga |
| F / Esc | Tela cheia no projetor / sair dela |
| H | Esconder o painel |
| B | Blackout (de novo volta a imagem) |
| P | Pânico: tela escura, Safe Mode e trocas automáticas paradas |
| T | Travar: nada muda sozinho, o visual continua reagindo |
| C | Próxima câmera (corte na mão) |

**Segurança visual:** o limitador de flash fica sempre ligado e segura a tela em até 3 flashes por segundo (2 no Safe Mode), inclusive de vídeos importados. Nenhum software garante segurança para pessoas fotossensíveis; evite strobo perto de quem pede.

**Notebook com vídeo integrado:** use **Modo Lite** em *Saída* (qualidade média e até 60 fps). Para testar no vídeo integrado de um notebook com duas placas: `$env:PULSO_GPU='integrada'` antes de abrir.

## Gravação

- 720p, 1080p ou 4K; 30 ou 60 fps; H.264 ou HEVC pelo NVENC (cai para o processador sem NVIDIA).
- Grava em `.parcial.mkv` + `.parcial.wav` e, ao parar, junta num `.mp4`. Se o app cair, os parciais aparecem no painel para **Recuperar**, ou:
  ```powershell
  C:\dev\pulso-target\release\pulso.exe --recuperar
  ```
- **Faixas separadas:** marque *Guardar vídeo e áudio separados também* para receber, além do MP4, `<nome> - video.mp4` (só imagem) e `<nome> - audio.wav` (som original), e acertar a sincronia em milissegundos num editor. O ajuste *Sincronia do áudio* já corrige o MP4 direto.
- Funciona sem projetor. A webcam pode entrar em picture-in-picture só no vídeo gravado.

## Presets

Em **Tema → Presets**: escreva um nome e clique em **Salvar** para guardar os ajustes do tema (cores, reações, efeitos). Clique num preset para aplicá-lo; o botão direito apaga ou regrava. **Exportar/Importar** gera o `pulso-presets.json`, para levar a outro computador.

## Problemas comuns

| Sintoma | O que fazer |
|---|---|
| "nada chegando" na fonte de áudio | A saída escolhida está parada ou é outra; confira o PC MASTER OUT do Rekordbox. |
| "Rekordbox aberto, mas sem saída no Windows" | O Rekordbox só está mandando som para a FLX4 (ASIO), que o Windows não deixa capturar. Ligue o **PC MASTER OUT** nas preferências de áudio do Rekordbox. |
| Automático pegou a saída errada | Escolha manualmente na lista; a escolha manual fica salva. Para voltar, clique em **Automático**. |
| FLX4 não abre com o Rekordbox aberto | Precisa do Windows MIDI Services (Windows 11 24H2/25H2 atualizado). |
| FPS baixo de repente | Monitor ou projetor em descanso; deixe ligado "Não deixar o Windows apagar a tela". |
| Link sem ninguém na sessão | Libere o Pulso no firewall para **rede privada**; ligue o LINK no Rekordbox. |
| Visual parece atrasado em relação ao som | TV ou projetor fora do *modo jogo* atrasam 30–100 ms: ligue o modo jogo/PC na TV. A webcam tem atraso próprio (~100 ms). Com Link, ajuste a compensação de latência. |
| Imagem atrasada em relação ao som com Link | Ajuste a compensação de latência (padrão 20 ms). |

Configuração em `%APPDATA%\NOISQUETA\config.json` (mesmas chaves do `localStorage` da versão web).

## Licença

O Ableton Link (crate `rusty_link`) é GPL-2.0: um executável com o Link fica sob GPL se for distribuído. `cargo build --release -p pulso --no-default-features` gera uma versão sem o Link.

## Novidades (30/11/2026)

Câmeras do set (webcam + celulares pela rede local, com papel e direção automática), família Câmera (Visão Noturna, Espelho 360, Recorte, VHS, Cybershot, Found Footage), Estilo do set, Playlist do set (XML do Rekordbox com sugestões), cortes 9:16 dos drops com legenda, gravação por QuickSync/AMF. Passo a passo em `TESTAR.md`.
