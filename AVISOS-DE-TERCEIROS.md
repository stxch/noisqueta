# Avisos de terceiros

O NOISQUETA (GPL-3.0-or-later) inclui ou usa os componentes abaixo.

| Componente | Uso | Licença |
| --- | --- | --- |
| Ableton Link (`rusty_link`) | sincronia com o Rekordbox | GPL-2.0-or-later |
| FFmpeg (build LGPL de BtbN/FFmpeg-Builds, sem x264/x265) | vídeo, webcam, gravação, cortes | LGPL-3.0-or-later (licença em `ffmpeg-LICENSE.txt` no pacote) |
| Bebas Neue | títulos do painel | SIL Open Font License 1.1 (`assets/fonts/OFL-BebasNeue.txt`) |
| Space Grotesk | texto do painel | SIL Open Font License 1.1 (`assets/fonts/OFL-SpaceGrotesk.txt`) |
| Space Mono | números do painel | SIL Open Font License 1.1 (`assets/fonts/OFL-SpaceMono.txt`) |
| wgpu, winit, egui, cpal, midir, realfft, image, tiny_http, rcgen, qrcode, serde e demais crates Rust | renderização, janelas, áudio, MIDI, rede | MIT, Apache-2.0, Zlib, ISC, BSD, BSL-1.0, MPL-2.0, Unicode-3.0 (todas compatíveis com a GPL-3.0; lista completa: `cargo tree -e normal --format "{p} {l}"`) |
| Runtime do Visual C++ (`msvcp140.dll`, `vcruntime140*.dll`) | executável do Windows | redistribuível da Microsoft |

O escudo NQT e a marca NOISQUETA não fazem parte da licença do código: são da
identidade visual do coletivo e não podem ser usados para representar outro
produto.

## Código-fonte do FFmpeg

O FFmpeg incluído é o build `ffmpeg-master-latest-win64-lgpl` de
<https://github.com/BtbN/FFmpeg-Builds>; o código-fonte correspondente está em
<https://github.com/FFmpeg/FFmpeg> e nos scripts de build daquele repositório.

## IA opcional do tema Spectral (baixada sob demanda, não vem no instalador)
- **ort** (crate Rust, MIT/Apache-2.0) — compilado no app, carrega a biblioteca em tempo de execução.
- **ONNX Runtime 1.24.4 com DirectML** (Microsoft, MIT) — `onnxruntime.dll`, baixada de nuget.org para `%APPDATA%\NOISQUETA\modelos` quando o usuário pede.
- **RTMO-s** (OpenMMLab MMPose, Apache-2.0) — `rtmo-s.onnx`, baixado de download.openmmlab.com para a mesma pasta.
