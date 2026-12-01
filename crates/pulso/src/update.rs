//! Atualização automática pelos Releases do GitHub (repositório público).
//!
//! Na abertura, uma thread pergunta à API do GitHub qual é o último release.
//! Se a versão for mais nova que a deste executável, baixa o instalador
//! (`NOISQUETA-Setup-*.exe`) em segundo plano. Nada é instalado no meio do set:
//! o instalador roda em modo silencioso **depois que o app fecha** (ou na hora,
//! pelo botão "reiniciar e atualizar", que reabre o app no fim).
//!
//! Usa o `curl.exe` que já vem no Windows 10/11 (sem biblioteca de rede no app).
//! Só age no executável instalado (`NOISQUETA.exe`); o `pulso.exe` de
//! desenvolvimento só verifica. `NOISQUETA_UPDATE=0` desliga.

use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex};

pub const REPO: &str = "stxch/noisqueta";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Versão comparada com o GitHub (`NOISQUETA_VERSAO_TESTE` finge outra, para testar a atualização).
fn current() -> String {
    std::env::var("NOISQUETA_VERSAO_TESTE").unwrap_or_else(|_| VERSION.to_string())
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Off,
    Checking,
    UpToDate,
    Downloading(String),
    /// Versão nova baixada, pronta para instalar ao fechar.
    Ready { version: String, setup: PathBuf },
    /// Versão nova existe, mas este exe não é o instalado (desenvolvimento).
    Available(String),
    Error(String),
}

pub type Shared = Arc<Mutex<State>>;

fn curl() -> Command {
    let mut c = Command::new("curl.exe");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    c
}

/// "v0.2.0-alpha" → (0, 2, 0, pré-lançamento?)
fn parse(v: &str) -> Option<(u32, u32, u32, bool)> {
    let v = v.trim().trim_start_matches(['v', 'V']);
    let (core, pre) = match v.split_once('-') {
        Some((c, _)) => (c, true),
        None => (v, false),
    };
    let mut it = core.split('.').map(|x| x.parse::<u32>().ok());
    Some((it.next()??, it.next().flatten().unwrap_or(0), it.next().flatten().unwrap_or(0), pre))
}

/// `a` é mais nova que `b`? Final ganha de pré-lançamento da mesma versão.
pub fn newer(a: &str, b: &str) -> bool {
    match (parse(a), parse(b)) {
        (Some(x), Some(y)) => (x.0, x.1, x.2, !x.3) > (y.0, y.1, y.2, !y.3),
        _ => false,
    }
}

fn installed() -> bool {
    std::env::current_exe().ok().and_then(|p| p.file_name().map(|n| n.eq_ignore_ascii_case("NOISQUETA.exe"))).unwrap_or(false)
}

pub fn start(enabled: bool) -> Shared {
    let st: Shared = Arc::new(Mutex::new(State::Off));
    if !enabled || std::env::var("NOISQUETA_UPDATE").is_ok_and(|v| v == "0") {
        return st;
    }
    *st.lock().unwrap() = State::Checking;
    let s2 = st.clone();
    std::thread::Builder::new()
        .name("noisqueta-update".into())
        .spawn(move || {
            let r = check_and_download(&s2);
            if let Err(e) = r {
                log::info!("atualização: {e}");
                *s2.lock().unwrap() = State::Error(e);
            }
        })
        .ok();
    st
}

fn check_and_download(st: &Shared) -> Result<(), String> {
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let out = curl()
        .args(["-sSL", "--max-time", "15", "-H", "Accept: application/vnd.github+json", "-H", "User-Agent: NOISQUETA-updater", &url])
        .output()
        .map_err(|e| format!("sem curl: {e}"))?;
    if !out.status.success() {
        return Err("sem internet ou GitHub fora do ar".into());
    }
    let j: serde_json::Value = serde_json::from_slice(&out.stdout).map_err(|e| format!("resposta inválida: {e}"))?;
    let tag = j["tag_name"].as_str().ok_or("nenhum release publicado ainda")?.to_string();
    let cur = current();
    if !newer(&tag, &cur) {
        log::info!("atualização: {cur} é a mais nova ({tag})");
        *st.lock().unwrap() = State::UpToDate;
        return Ok(());
    }
    let asset = j["assets"]
        .as_array()
        .and_then(|a| {
            a.iter().find(|x| {
                let n = x["name"].as_str().unwrap_or("");
                n.starts_with("NOISQUETA-Setup") && n.ends_with(".exe")
            })
        })
        .and_then(|x| x["browser_download_url"].as_str())
        .ok_or("o release não tem o instalador")?
        .to_string();
    if !installed() {
        log::info!("atualização: {tag} disponível (executável de desenvolvimento, não instala)");
        *st.lock().unwrap() = State::Available(tag);
        return Ok(());
    }
    *st.lock().unwrap() = State::Downloading(tag.clone());
    let dir = std::env::temp_dir().join("NOISQUETA-atualizacao");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let setup = dir.join(format!("NOISQUETA-Setup-{}.exe", tag.trim_start_matches('v')));
    let ok = curl()
        .args(["-sSL", "--fail", "--max-time", "900", "-o"])
        .arg(&setup)
        .arg(&asset)
        .status()
        .map_err(|e| e.to_string())?
        .success();
    if !ok || std::fs::metadata(&setup).map(|m| m.len() < 1_000_000).unwrap_or(true) {
        let _ = std::fs::remove_file(&setup);
        return Err("download do instalador falhou".into());
    }
    log::info!("atualização: {tag} baixada em {}", setup.display());
    *st.lock().unwrap() = State::Ready { version: tag, setup };
    Ok(())
}

/// Chamada ao fechar o app: roda o instalador baixado em modo silencioso.
/// O instalador fecha o que ainda estiver segurando o exe (CloseApplications)
/// e, com `reopen`, abre o app de novo no fim. Log em
/// `%TEMP%\NOISQUETA-atualizacao\instalacao.log`.
///
/// Antes passava por um PowerShell sem console que esperava este processo;
/// ele morria sem rodar o instalador. Agora o instalador é chamado direto.
pub fn install_on_exit(st: &Shared, reopen: bool) {
    let State::Ready { setup, version } = st.lock().unwrap().clone() else { return };
    let log = setup.with_file_name("instalacao.log");
    let mut c = Command::new(&setup);
    c.arg("/VERYSILENT").arg("/SUPPRESSMSGBOXES").arg("/NORESTART").arg(format!("/LOG={}", log.display()));
    if reopen {
        c.arg("/REABRIR");
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // processo separado (não morre junto com o app) e sem console
        c.creation_flags(0x0000_0008 | 0x0000_0200); // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP
    }
    match c.spawn() {
        Ok(_) => log::info!("atualização: instalando {version} (log em {})", log.display()),
        Err(e) => log::warn!("atualização: não consegui iniciar o instalador: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::newer;

    #[test]
    fn compara_versoes() {
        assert!(newer("v0.2.0", "0.1.0"));
        assert!(newer("v0.1.1-alpha", "0.1.0"));
        assert!(newer("v0.1.0", "0.1.0-alpha"));
        assert!(!newer("v0.1.0-alpha", "0.1.0"));
        assert!(!newer("v0.1.0", "0.1.0"));
        assert!(!newer("lixo", "0.1.0"));
    }
}
