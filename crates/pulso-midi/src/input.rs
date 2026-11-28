//! Entrada MIDI via midir (WinMM no Windows). Com o Windows MIDI Services
//! (multi-cliente), a FLX4 abre aqui e no Rekordbox ao mesmo tempo.
//!
//! O callback do midir só empurra as mensagens numa fila sem lock; o app
//! esvazia a fila a cada quadro. A cada 2 s a lista de portas é conferida:
//! se a FLX4 for desconectada/reconectada, a conexão é refeita sozinha.

use midir::{MidiInput, MidiInputConnection};
use std::time::{Duration, Instant};

pub struct MidiIn {
    conns: Vec<(String, MidiInputConnection<()>)>,
    rings: Vec<rtrb::Consumer<[u8; 3]>>,
    last_scan: Option<Instant>,
    pub status: String,
    pub flx: bool,
    pub ports: Vec<String>,
    pub error: Option<String>,
}

impl Default for MidiIn {
    fn default() -> Self {
        Self::new()
    }
}

impl MidiIn {
    pub fn new() -> Self {
        Self { conns: vec![], rings: vec![], last_scan: None, status: "Procurando a FLX4…".into(), flx: false, ports: vec![], error: None }
    }

    /// Esvazia as mensagens recebidas.
    pub fn drain(&mut self, mut f: impl FnMut([u8; 3])) {
        for r in &mut self.rings {
            while let Ok(m) = r.pop() {
                f(m);
            }
        }
    }

    /// Confere as portas (a cada 2 s, ou já se `force`) e reconecta se mudaram.
    pub fn scan(&mut self, force: bool) {
        if !force && self.last_scan.is_some_and(|t| t.elapsed() < Duration::from_secs(2)) {
            return;
        }
        self.last_scan = Some(Instant::now());
        let names = match MidiInput::new("pulso-lista") {
            Ok(mi) => mi.ports().iter().filter_map(|p| mi.port_name(p).ok()).collect::<Vec<_>>(),
            Err(e) => {
                self.status = format!("MIDI indisponível: {e}");
                return;
            }
        };
        // como no web: se houver FLX4, só ela; senão, ouve todas
        let flx: Vec<String> = names.iter().filter(|n| n.to_lowercase().contains("flx4")).cloned().collect();
        let want = if flx.is_empty() { names.clone() } else { flx.clone() };
        let have: Vec<String> = self.conns.iter().map(|c| c.0.clone()).collect();
        if want == have && names == self.ports && !force {
            return;
        }
        self.ports = names.clone();
        self.flx = !flx.is_empty();
        self.conns.clear(); // fecha as antigas
        self.rings.clear();
        self.error = None;
        for name in &want {
            match connect(name) {
                Ok((conn, ring)) => {
                    self.conns.push((name.clone(), conn));
                    self.rings.push(ring);
                }
                Err(e) => {
                    log::warn!("MIDI {name}: {e}");
                    self.error = Some(format!(
                        "Não abriu {name}: {e}. Se o Rekordbox está usando a FLX4, o Windows precisa do Windows MIDI Services (multi-cliente)."
                    ));
                }
            }
        }
        self.status = if self.flx && !self.conns.is_empty() {
            "DDJ-FLX4 reconhecida. Preset carregado: todos os controles dos dois canais estão ativos.".into()
        } else if self.flx {
            "DDJ-FLX4 encontrada, mas não abriu (veja o erro abaixo).".into()
        } else if !self.conns.is_empty() {
            format!("Nenhuma FLX4 encontrada. Ouvindo: {} (o preset é feito para a FLX4).", want.join(", "))
        } else {
            "Nenhuma controladora MIDI encontrada. Ligue a FLX4 no USB.".into()
        };
        log::info!("MIDI: {}", self.status);
    }
}

fn connect(name: &str) -> Result<(MidiInputConnection<()>, rtrb::Consumer<[u8; 3]>), String> {
    let mut mi = MidiInput::new("pulso").map_err(|e| e.to_string())?;
    mi.ignore(midir::Ignore::All); // sysex, clock e active sensing não interessam
    let port = mi.ports().into_iter().find(|p| mi.port_name(p).map(|n| n == name).unwrap_or(false)).ok_or("porta sumiu")?;
    let (mut prod, cons) = rtrb::RingBuffer::<[u8; 3]>::new(4096);
    let conn = mi
        .connect(
            &port,
            "pulso-in",
            move |_, msg, _| {
                if msg.len() >= 2 {
                    let _ = prod.push([msg[0], msg[1], msg.get(2).copied().unwrap_or(0)]);
                }
            },
            (),
        )
        .map_err(|e| e.to_string())?;
    Ok((conn, cons))
}
