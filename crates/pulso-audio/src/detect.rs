//! Descoberta automática da fonte de áudio (Windows).
//!
//! Lê as sessões de áudio de cada saída ativa (as mesmas que aparecem no
//! "Mixer de volume" do Windows): se o Rekordbox tem uma sessão aberta numa
//! saída, é nela que o PC MASTER OUT está tocando, e o Pulso faz loopback dela.
//! O medidor de pico de cada saída e de cada sessão diz se há som passando.
//! Nada aqui abre stream de áudio; uma varredura custa poucos milissegundos.

/// Uma saída ativa e o que está tocando nela agora.
#[derive(Clone, Debug, Default)]
pub struct Endpoint {
    /// Mesmo nome que o cpal usa (nome amigável do dispositivo).
    pub name: String,
    pub is_default: bool,
    /// Pico do que sai no dispositivo (0..1).
    pub peak: f32,
    /// Sessão do Rekordbox nessa saída, se houver.
    pub rekordbox: Option<AppSession>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct AppSession {
    /// Sessão em estado ativo (o Rekordbox está com o stream aberto nela).
    pub active: bool,
    pub peak: f32,
}

impl AppSession {
    /// Sessão em uso agora (as inativas são restos de quando a saída foi usada).
    pub fn live(&self) -> bool {
        self.active || self.peak > PEAK_ON
    }
}

/// Fotografia das saídas.
#[derive(Clone, Debug, Default)]
pub struct Scan {
    pub endpoints: Vec<Endpoint>,
    /// O processo do Rekordbox está aberto.
    pub rekordbox_running: bool,
}

/// Pico mínimo para contar como "tem som".
pub const PEAK_ON: f32 = 0.001;

impl Scan {
    /// Saída onde o Rekordbox toca agora: com som antes de só aberta; num
    /// empate fica com `prefer` (a atual), para não ficar trocando.
    pub fn rekordbox_endpoint(&self, prefer: Option<&str>) -> Option<&Endpoint> {
        let score = |e: &Endpoint| e.rekordbox.filter(|s| s.live()).map(|s| (s.peak > PEAK_ON) as u8);
        let best = self.endpoints.iter().filter_map(score).max()?;
        let mut it = self.endpoints.iter().filter(|e| score(e) == Some(best));
        let first = it.clone().next();
        it.find(|e| Some(e.name.as_str()) == prefer).or(first)
    }

    pub fn get(&self, name: &str) -> Option<&Endpoint> {
        self.endpoints.iter().find(|e| e.name == name)
    }

    pub fn loudest(&self) -> Option<&Endpoint> {
        self.endpoints.iter().filter(|e| e.peak > PEAK_ON).max_by(|a, b| a.peak.total_cmp(&b.peak))
    }

    pub fn default_endpoint(&self) -> Option<&Endpoint> {
        self.endpoints.iter().find(|e| e.is_default)
    }
}

/// Por que a escolha automática ficou nessa saída.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// O Rekordbox está tocando nela.
    Rekordbox,
    /// É a saída que tem som agora.
    Playing,
    /// Nada tocando: saída padrão do Windows.
    Default,
}

/// Escolha da fonte no modo automático, com histerese para não ficar trocando.
#[derive(Default)]
pub struct AutoPicker {
    pub current: Option<String>,
    pub reason: Option<Reason>,
    /// Varreduras seguidas em que a saída atual ficou muda e outra tinha som.
    quiet_polls: u32,
}

impl AutoPicker {
    /// Varreduras (a cada ~1 s) de silêncio antes de trocar para outra saída com som.
    pub const SWITCH_AFTER: u32 = 3;

    /// Atualiza com uma varredura nova. Devolve `Some(nome)` quando a fonte deve mudar.
    pub fn update(&mut self, s: &Scan) -> Option<String> {
        let (want, why) = self.decide(s)?;
        self.reason = Some(why);
        if self.current.as_deref() == Some(want.as_str()) {
            return None;
        }
        self.current = Some(want.clone());
        self.quiet_polls = 0;
        Some(want)
    }

    fn decide(&mut self, s: &Scan) -> Option<(String, Reason)> {
        // 1) o Rekordbox manda: é a saída do PC MASTER OUT
        if let Some(e) = s.rekordbox_endpoint(self.current.as_deref()) {
            self.quiet_polls = 0;
            return Some((e.name.clone(), Reason::Rekordbox));
        }
        let cur = self.current.as_deref().and_then(|n| s.get(n));
        let keep = |c: &Endpoint, r: Option<Reason>| {
            // a atual deixou de ser "do Rekordbox" (ele fechou ou parou a saída)
            let r = match r {
                Some(Reason::Rekordbox) | None => if c.peak > PEAK_ON { Reason::Playing } else { Reason::Default },
                Some(r) => r,
            };
            Some((c.name.clone(), r))
        };
        // 2) a atual ainda tem som: fica
        if let Some(c) = cur.filter(|c| c.peak > PEAK_ON) {
            self.quiet_polls = 0;
            return keep(c, Some(Reason::Playing));
        }
        // 3) outra saída tem som: troca depois de alguns segundos de silêncio na atual
        if let Some(l) = s.loudest() {
            let Some(c) = cur else { return Some((l.name.clone(), Reason::Playing)) };
            self.quiet_polls += 1;
            if self.quiet_polls >= Self::SWITCH_AFTER {
                return Some((l.name.clone(), Reason::Playing));
            }
            return keep(c, self.reason);
        }
        self.quiet_polls = 0;
        // 4) silêncio geral: mantém a atual ou usa a padrão
        match cur {
            Some(c) => keep(c, self.reason),
            None => s.default_endpoint().or(s.endpoints.first()).map(|e| (e.name.clone(), Reason::Default)),
        }
    }
}

#[cfg(windows)]
pub fn scan() -> Scan {
    imp::scan().unwrap_or_else(|e| {
        log::warn!("varredura das saídas de áudio: {e}");
        Scan::default()
    })
}

#[cfg(not(windows))]
pub fn scan() -> Scan {
    Scan::default()
}

#[cfg(windows)]
mod imp {
    use super::{AppSession, Endpoint, Scan};
    use windows::core::{Interface, PWSTR};
    use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
    use windows::Win32::Media::Audio::{
        eConsole, eRender, AudioSessionStateActive, IAudioSessionControl2, IAudioSessionManager2, IMMDevice,
        IMMDeviceEnumerator, MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
    };
    use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    const RB: &str = "rekordbox.exe";

    fn exe_name(pid: u32) -> Option<String> {
        if pid == 0 {
            return None;
        }
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let mut buf = [0u16; 520];
            let mut len = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
            let _ = CloseHandle(h);
            if !ok {
                return None;
            }
            let path = String::from_utf16_lossy(&buf[..len as usize]);
            path.rsplit(['\\', '/']).next().map(str::to_string)
        }
    }

    unsafe fn friendly_name(d: &IMMDevice) -> windows::core::Result<String> {
        let store = d.OpenPropertyStore(STGM_READ)?;
        let v = store.GetValue(&PKEY_Device_FriendlyName)?;
        let p = PropVariantToStringAlloc(&v)?;
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as *const _));
        Ok(s)
    }

    unsafe fn device_id(d: &IMMDevice) -> Option<String> {
        let p = d.GetId().ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s
    }

    pub fn scan() -> windows::core::Result<Scan> {
        unsafe {
            // a thread pode já ter COM iniciado em outro modo: tanto faz
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let def_id = en.GetDefaultAudioEndpoint(eRender, eConsole).ok().and_then(|d| device_id(&d));
            let coll = en.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
            let mut out = Scan::default();
            for i in 0..coll.GetCount()? {
                let Ok(d) = coll.Item(i) else { continue };
                let Ok(name) = friendly_name(&d) else { continue };
                let is_default = def_id.is_some() && device_id(&d) == def_id;
                let peak = d
                    .Activate::<IAudioMeterInformation>(CLSCTX_ALL, None)
                    .and_then(|m| m.GetPeakValue())
                    .unwrap_or(0.0);
                let mut rb: Option<AppSession> = None;
                if let Ok(se) = d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None).and_then(|m| m.GetSessionEnumerator()) {
                    for j in 0..se.GetCount().unwrap_or(0) {
                        let Ok(c) = se.GetSession(j) else { continue };
                        let Ok(pid) = c.cast::<IAudioSessionControl2>().and_then(|c2| c2.GetProcessId()) else { continue };
                        if !exe_name(pid).is_some_and(|n| n.eq_ignore_ascii_case(RB)) {
                            continue;
                        }
                        out.rekordbox_running = true;
                        let active = c.GetState().is_ok_and(|s| s == AudioSessionStateActive);
                        let sp = c.cast::<IAudioMeterInformation>().and_then(|m| m.GetPeakValue()).unwrap_or(0.0);
                        let e = rb.get_or_insert(AppSession::default());
                        e.active |= active;
                        e.peak = e.peak.max(sp);
                    }
                }
                out.endpoints.push(Endpoint { name, is_default, peak, rekordbox: rb });
            }
            if !out.rekordbox_running {
                out.rekordbox_running = process_running(RB);
            }
            Ok(out)
        }
    }

    /// O Rekordbox pode estar aberto sem sessão de áudio no Windows (PC MASTER
    /// OUT desligado, só ASIO na FLX4).
    fn process_running(exe: &str) -> bool {
        use windows::Win32::System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
        };
        unsafe {
            let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return false };
            let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            let mut found = false;
            let mut ok = Process32FirstW(snap, &mut e).is_ok();
            while ok {
                let n = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
                if String::from_utf16_lossy(&e.szExeFile[..n]).eq_ignore_ascii_case(exe) {
                    found = true;
                    break;
                }
                ok = Process32NextW(snap, &mut e).is_ok();
            }
            let _ = CloseHandle(snap);
            found
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ep(name: &str, def: bool, peak: f32, rb: Option<(bool, f32)>) -> Endpoint {
        Endpoint { name: name.into(), is_default: def, peak, rekordbox: rb.map(|(active, peak)| AppSession { active, peak }) }
    }

    fn scan(eps: Vec<Endpoint>) -> Scan {
        Scan { endpoints: eps, rekordbox_running: true }
    }

    #[test]
    fn rekordbox_ganha_de_tudo() {
        let mut p = AutoPicker::default();
        let s = scan(vec![ep("Padrão", true, 0.5, None), ep("fifine", false, 0.0, Some((true, 0.0)))]);
        assert_eq!(p.update(&s).as_deref(), Some("fifine"));
        assert_eq!(p.reason, Some(Reason::Rekordbox));
        assert_eq!(p.update(&s), None);
    }

    #[test]
    fn sessao_parada_do_rekordbox_nao_conta() {
        let s = scan(vec![ep("Padrão", true, 0.0, None), ep("velha", false, 0.0, Some((false, 0.0)))]);
        assert!(s.rekordbox_endpoint(None).is_none());
        let mut p = AutoPicker::default();
        assert_eq!(p.update(&s).as_deref(), Some("Padrão"));
        assert_eq!(p.reason, Some(Reason::Default));
    }

    #[test]
    fn rekordbox_muda_de_saida_e_o_pulso_vai_junto() {
        let mut p = AutoPicker::default();
        let a = scan(vec![ep("Realtek", true, 0.0, Some((true, 0.0))), ep("fifine", false, 0.0, Some((false, 0.0)))]);
        assert_eq!(p.update(&a).as_deref(), Some("Realtek"));
        let b = scan(vec![ep("Realtek", true, 0.0, Some((false, 0.0))), ep("fifine", false, 0.3, Some((true, 0.3)))]);
        assert_eq!(p.update(&b).as_deref(), Some("fifine"));
    }

    #[test]
    fn duas_sessoes_iguais_fica_na_atual() {
        let mut p = AutoPicker::default();
        let s = scan(vec![ep("A", false, 0.2, Some((true, 0.2))), ep("B", false, 0.2, Some((true, 0.2)))]);
        let first = p.update(&s).unwrap();
        for _ in 0..5 {
            assert_eq!(p.update(&s), None);
        }
        assert_eq!(p.current.as_deref(), Some(first.as_str()));
    }

    #[test]
    fn rekordbox_com_som_ganha_da_sessao_so_aberta() {
        let s = scan(vec![ep("X", false, 0.0, Some((true, 0.0))), ep("Y", false, 0.2, Some((true, 0.2)))]);
        assert_eq!(s.rekordbox_endpoint(Some("X")).map(|e| e.name.as_str()), Some("Y"));
    }

    #[test]
    fn sem_rekordbox_vai_para_quem_tem_som_e_nao_fica_pulando() {
        let mut p = AutoPicker::default();
        let sem = |a: f32, b: f32| Scan { endpoints: vec![ep("A", true, a, None), ep("B", false, b, None)], rekordbox_running: false };
        assert_eq!(p.update(&sem(0.0, 0.0)).as_deref(), Some("A"));
        assert_eq!(p.reason, Some(Reason::Default));
        // a atual (A) está muda há pouco tempo: espera
        assert_eq!(p.update(&sem(0.0, 0.3)), None);
        assert_eq!(p.update(&sem(0.0, 0.3)), None);
        assert_eq!(p.update(&sem(0.0, 0.3)).as_deref(), Some("B"));
        assert_eq!(p.reason, Some(Reason::Playing));
        // B continua tocando e A ganha som também: fica em B
        for _ in 0..5 {
            assert_eq!(p.update(&sem(0.9, 0.2)), None);
        }
        // silêncio geral: mantém
        for _ in 0..5 {
            assert_eq!(p.update(&sem(0.0, 0.0)), None);
        }
        assert_eq!(p.current.as_deref(), Some("B"));
    }
}
