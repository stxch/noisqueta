//! Cortes curtos para Reels, TikTok e Shorts, gerados do set gravado.
//!
//! Durante a gravação o app anota os momentos (drops, build-ups, trocas de
//! tema e de câmera) com o tempo da gravação. Ao parar, para cada drop (até
//! 3, os mais espaçados) sai um vídeo vertical 9:16 que começa 1,5 s antes
//! do drop — o impacto cai nos primeiros 3 segundos, que é o que segura quem
//! está rolando o feed — e uma legenda com hashtags.

use anyhow::{anyhow, Context, Result};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Clone, Debug)]
pub struct Event {
    /// Segundos desde o começo da gravação.
    pub t: f32,
    /// "drop", "buildup", "tema:<nome>", "camera:<nome>", "marca" (o DJ marcou).
    pub kind: String,
}

#[derive(Clone, Debug)]
pub struct ClipOpts {
    /// Duração de cada corte (s).
    pub secs: f32,
    /// Hashtags fixas do DJ (ex.: "#seudj #suafesta").
    pub tags: String,
    /// Temas usados no set (para as hashtags).
    pub themes: Vec<String>,
}

/// Escolhe os inícios de corte. Primeiro os momentos que o DJ marcou (tecla
/// M ou botão MARCAR; o corte fica com o momento no meio, até 8 marcas),
/// depois até `max` drops espaçados de pelo menos o tamanho do corte; sem
/// nada disso, momentos a 30%, 55% e 80% do set.
pub fn pick_starts(events: &[Event], total: f32, secs: f32, max: usize) -> Vec<f32> {
    let lead = 1.5;
    let mut marks: Vec<f32> = Vec::new();
    for e in events.iter().filter(|e| e.kind == "marca") {
        let s = (e.t - secs * 0.5).clamp(0.0, (total - secs).max(0.0));
        if marks.len() < 8 && marks.iter().all(|&o| (o - s).abs() >= secs * 0.5) {
            marks.push(s);
        }
    }
    let mut out: Vec<f32> = Vec::new();
    for e in events.iter().filter(|e| e.kind == "drop") {
        let s = (e.t - lead).max(0.0);
        if s + secs <= total + 0.5 && out.iter().all(|&o| (o - s).abs() >= secs) {
            out.push(s);
        }
    }
    if out.len() > max {
        // fica com os mais espaçados ao longo do set
        let step = out.len() as f32 / max as f32;
        out = (0..max).map(|i| out[(i as f32 * step) as usize]).collect();
    }
    if out.is_empty() && total > secs + 2.0 {
        for f in [0.3, 0.55, 0.8] {
            let s = (total * f - secs * 0.5).clamp(0.0, (total - secs).max(0.0));
            if out.iter().all(|&o| (o - s).abs() >= secs) {
                out.push(s);
            }
        }
        out.truncate(max);
    }
    // marcas primeiro; drops que caem em cima de uma marca saem
    out.retain(|&d| marks.iter().all(|&m| (m - d).abs() >= secs * 0.5));
    marks.extend(out);
    marks
}

pub fn hashtags(o: &ClipOpts) -> String {
    let mut t: Vec<String> = vec!["#djset".into(), "#bedroomdj".into(), "#underground".into(), "#noisqueta".into(), "#nqt".into()];
    for th in &o.themes {
        let tag = match th.as_str() {
            "vhs" => "#vhs",
            "found" => "#foundfootage",
            "cyber" => "#cybershot",
            "noite" => "#nightvision",
            "esfera" => "#360",
            "xerox" => "#xerox",
            "analog" => "#analog",
            _ => continue,
        };
        if !t.iter().any(|x| x == tag) {
            t.push(tag.into());
        }
    }
    for w in o.tags.split_whitespace() {
        let w = if w.starts_with('#') { w.to_string() } else { format!("#{w}") };
        if !t.contains(&w) {
            t.push(w);
        }
    }
    t.join(" ")
}

/// Gera os cortes de `mp4` (gravação pronta). Devolve os arquivos criados.
pub fn make(mp4: &Path, events: &[Event], total: f32, o: &ClipOpts) -> Result<Vec<PathBuf>> {
    let ff = pulso_media::ffmpeg::ffmpeg_path().ok_or_else(|| anyhow!("ffmpeg não encontrado"))?;
    let stem = mp4.with_extension("");
    let starts = pick_starts(events, total, o.secs, 3);
    let mut out = Vec::new();
    // o ffmpeg do pacote é LGPL (sem x264): tenta os codificadores em ordem
    let encoders: [&[&str]; 5] = [
        &["-c:v", "libx264", "-preset", "veryfast", "-crf", "19"],
        &["-c:v", "h264_nvenc", "-preset", "p5", "-b:v", "14M"],
        &["-c:v", "h264_qsv", "-b:v", "14M"],
        &["-c:v", "h264_amf", "-b:v", "14M"],
        &["-c:v", "h264_mf", "-rate_control", "cbr", "-b:v", "14M"],
    ];
    let mut enc_ok: Option<usize> = None;
    for (i, s) in starts.iter().enumerate() {
        let dst = PathBuf::from(format!("{} - corte {} (9x16).mp4", stem.display(), i + 1));
        let mut last_err = String::new();
        let tries: Vec<usize> = match enc_ok { Some(k) => vec![k], None => (0..encoders.len()).collect() };
        let mut done = false;
        for k in tries {
            let mut c = Command::new(&ff);
            crate::recorder::no_window(&mut c);
            c.args(["-hide_banner", "-loglevel", "error", "-y", "-ss", &format!("{s:.2}"), "-t", &format!("{:.2}", o.secs), "-i"]).arg(mp4);
            // centro do quadro em pé, 1080×1920; leve nitidez para o feed
            c.args(["-vf", "crop=ih*9/16:ih,scale=1080:1920:flags=lanczos,unsharp=3:3:0.4"]);
            c.args(encoders[k]);
            c.args(["-pix_fmt", "yuv420p", "-c:a", "aac", "-b:a", "256k", "-movflags", "+faststart"]);
            c.arg(&dst);
            let r = c.stdin(Stdio::null()).output().context("rodar ffmpeg")?;
            if r.status.success() {
                enc_ok = Some(k);
                done = true;
                break;
            }
            last_err = String::from_utf8_lossy(&r.stderr).trim().to_string();
        }
        if !done {
            return Err(anyhow!("corte {}: {last_err}", i + 1));
        }
        out.push(dst);
    }
    if !out.is_empty() {
        let txt = PathBuf::from(format!("{} - legenda.txt", stem.display()));
        let body = format!(
            "Set ao vivo com visuais da NOISQUETA.\n\n{}\n\nCortes: {}\nDrops marcados: {}\n",
            hashtags(o),
            out.iter().filter_map(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).collect::<Vec<_>>().join(", "),
            events.iter().filter(|e| e.kind == "drop").map(|e| format!("{:02}:{:02}", (e.t / 60.0) as u32, (e.t % 60.0) as u32)).collect::<Vec<_>>().join(" "),
        );
        std::fs::write(&txt, body).context("salvar a legenda")?;
        out.push(txt);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(t: f32, k: &str) -> Event {
        Event { t, kind: k.into() }
    }

    #[test]
    fn cortes_comecam_antes_do_drop_e_nao_se_sobrepoem() {
        let e = vec![ev(30.0, "drop"), ev(40.0, "drop"), ev(120.0, "drop"), ev(300.0, "drop"), ev(400.0, "drop")];
        let s = pick_starts(&e, 420.0, 15.0, 3);
        assert_eq!(s.len(), 3);
        assert!((s[0] - 28.5).abs() < 0.01, "1,5 s antes do drop");
        for w in s.windows(2) {
            assert!(w[1] - w[0] >= 15.0);
        }
    }

    #[test]
    fn marca_do_dj_vira_corte_com_o_momento_no_meio() {
        let e = vec![ev(100.0, "marca"), ev(101.0, "drop"), ev(300.0, "drop")];
        let s = pick_starts(&e, 600.0, 30.0, 3);
        assert!((s[0] - 85.0).abs() < 0.01, "marca no meio do corte: {s:?}");
        assert_eq!(s.len(), 2, "o drop colado na marca não vira outro corte: {s:?}");
    }

    #[test]
    fn sem_drop_usa_momentos_do_set() {
        let s = pick_starts(&[], 600.0, 30.0, 3);
        assert_eq!(s.len(), 3);
        assert!(s.iter().all(|&x| x >= 0.0 && x + 30.0 <= 600.0));
    }

    #[test]
    fn hashtags_sem_repetir() {
        let o = ClipOpts { secs: 15.0, tags: "seudj #seudj festa".into(), themes: vec!["vhs".into(), "vhs".into(), "noite".into()] };
        let h = hashtags(&o);
        assert_eq!(h.matches("#seudj").count(), 1);
        assert!(h.contains("#vhs") && h.contains("#nightvision") && h.contains("#festa"));
    }
}
