//! Saída para o projetor: escolher o monitor e manter a tela acordada.
//!
//! Projetor ou TV no HDMI é só mais um monitor do Windows (modo Estender).

/// Um monitor conectado (o que importa para escolher a saída).
#[derive(Clone, Debug, PartialEq)]
pub struct Mon {
    pub name: String,
    pub w: u32,
    pub h: u32,
    pub hz: u32,
    pub x: i32,
    pub y: i32,
}

/// Qual monitor recebe a saída em tela cheia (`None` = fica em janela).
///
/// - `want`: nome escolhido no painel (vazio = automático: a outra tela);
/// - `want_size`: resolução do monitor escolhido da última vez. Ao replugar o
///   cabo o Windows às vezes troca o nome (`DISPLAY1` → `DISPLAY5`); se o nome
///   sumiu mas há outra tela com a mesma resolução, é ela;
/// - `ctrl`: monitor onde está o painel (o automático nunca o usa).
pub fn choose(mons: &[Mon], want: &str, want_size: Option<[u32; 2]>, ctrl: Option<&str>) -> Option<usize> {
    let not_ctrl = |m: &Mon| Some(m.name.as_str()) != ctrl;
    if !want.is_empty() {
        if let Some(i) = mons.iter().position(|m| m.name == want) {
            return Some(i);
        }
        let [w, h] = want_size?;
        return mons.iter().position(|m| m.w == w && m.h == h && not_ctrl(m));
    }
    mons.iter().position(not_ctrl)
}

/// Rótulo para o painel: "DISPLAY2 · 1920×1080 @ 60 Hz".
pub fn label(m: &Mon) -> String {
    let short = m.name.trim_start_matches(r"\\.\");
    let hz = if m.hz > 0 { format!(" @ {} Hz", m.hz) } else { String::new() };
    format!("{short} · {}×{}{hz}", m.w, m.h)
}

/// Impede o Windows de apagar a tela ou suspender durante o set
/// (um monitor/projetor em descanso trava a saída esperando a tela).
pub fn keep_awake(on: bool) {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn SetThreadExecutionState(flags: u32) -> u32;
        }
        const ES_CONTINUOUS: u32 = 0x8000_0000;
        const ES_SYSTEM_REQUIRED: u32 = 0x0000_0001;
        const ES_DISPLAY_REQUIRED: u32 = 0x0000_0002;
        let flags = if on { ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED } else { ES_CONTINUOUS };
        // SAFETY: função do Windows sem ponteiros; só muda o estado de energia da thread
        let prev = unsafe { SetThreadExecutionState(flags) };
        if prev == 0 {
            log::warn!("o Windows recusou o pedido de manter a tela acordada");
        } else {
            log::info!("tela {}", if on { "mantida acordada durante o set" } else { "liberada para apagar" });
        }
    }
    #[cfg(not(windows))]
    let _ = on;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(name: &str, w: u32, h: u32) -> Mon {
        Mon { name: name.into(), w, h, hz: 60, x: 0, y: 0 }
    }

    #[test]
    fn automatico_pega_a_outra_tela() {
        let ms = [m("DISPLAY1", 1920, 1080), m("DISPLAY2", 1280, 720)];
        assert_eq!(choose(&ms, "", None, Some("DISPLAY1")), Some(1));
        assert_eq!(choose(&ms, "", None, Some("DISPLAY2")), Some(0));
    }

    #[test]
    fn so_uma_tela_fica_em_janela() {
        let ms = [m("DISPLAY1", 1920, 1080)];
        assert_eq!(choose(&ms, "", None, Some("DISPLAY1")), None);
    }

    #[test]
    fn escolhido_pelo_nome() {
        let ms = [m("DISPLAY1", 1920, 1080), m("DISPLAY2", 1280, 720), m("DISPLAY3", 3840, 2160)];
        assert_eq!(choose(&ms, "DISPLAY3", Some([3840, 2160]), Some("DISPLAY1")), Some(2));
        // o usuário pode escolher até a tela do painel de propósito
        assert_eq!(choose(&ms, "DISPLAY1", None, Some("DISPLAY1")), Some(0));
    }

    #[test]
    fn nome_mudou_ao_replugar_acha_pela_resolucao() {
        let ms = [m("DISPLAY1", 1920, 1080), m("DISPLAY5", 1280, 800)];
        assert_eq!(choose(&ms, "DISPLAY2", Some([1280, 800]), Some("DISPLAY1")), Some(1));
    }

    #[test]
    fn projetor_desconectado_fica_em_janela() {
        let ms = [m("DISPLAY1", 1920, 1080)];
        assert_eq!(choose(&ms, "DISPLAY2", Some([1920, 1080]), Some("DISPLAY1")), None, "não pula para a tela do painel");
    }
}
