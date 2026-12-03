//! Janela de controle (egui): preview, tema, fonte de áudio, cores e níveis,
//! efeitos, sensibilidade, saída para o projetor e mídia.

use egui::{Color32, RichText};
use pulso_audio::{AudioStatus, DeviceInfo, DeviceKind, Source};
use pulso_core::themes::FX;
use pulso_core::transition::TRN;
use pulso_midi::preset::{fmt_key, PADMODES};
use pulso_midi::{Controller, Shape};
use pulso_core::{hex_rgb, rgb_hex, Params, Signals, ThemeId, ORDER};

#[derive(Clone, Debug)]
pub struct MonInfo {
    pub name: String,
    pub label: String,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Stats {
    pub fps: f32,
    pub frame_ms: f32,
    pub worst_ms: f32,
    pub render_w: u32,
    pub render_h: u32,
}

/// Estado da gravação mostrado no painel.
pub struct RecUi {
    pub active: bool,
    pub elapsed: f32,
    pub bytes: u64,
    pub written: u64,
    pub duplicated: u64,
    pub dropped: u64,
    pub encoder: &'static str,
    pub size: Option<(u32, u32, u32)>,
    pub cpu: Option<f32>,
    pub gpu: Option<(f32, f32)>,
    pub finish: Option<crate::recorder::Finish>,
    pub partials: Vec<String>,
    pub folder: String,
}

/// Efeitos dos pads: o que o DJ pôs em cada pad do Pad FX e na lista do Beat
/// FX do Rekordbox; o visual de cada um imita o som.
fn fx_section(ui: &mut egui::Ui, u: &mut UiCtx) {
    use pulso_core::fxmap::SoundFx;
    section(ui, "Efeitos dos pads", true, |ui| {
        ui.label(RichText::new("Escolha o efeito que está em cada pad no seu Rekordbox. A imagem faz o mesmo que o som: eco repete, reverb espalha e demora a sumir, roll repete no ritmo, trans corta a luz, vinyl brake freia.").small().color(DIM));
        let mut ch = false;
        let pick = |ui: &mut egui::Ui, id: (&str, usize), fx: &mut SoundFx| -> bool {
            let mut c = false;
            egui::ComboBox::from_id_salt(id).selected_text(fx.label()).width(104.0).show_ui(ui, |ui| {
                for f in SoundFx::ALL {
                    if ui.selectable_label(*fx == f, f.label()).on_hover_text(f.visual()).clicked() {
                        *fx = f;
                        c = true;
                    }
                }
            });
            c
        };
        for (bank, name) in [(0usize, "PAD FX 1"), (1, "PAD FX 2")] {
            ui.label(RichText::new(name).font(bebas(17.0)));
            egui::Grid::new(("pads", bank)).num_columns(4).spacing([6.0, 6.0]).show(ui, |ui| {
                for i in 0..8 {
                    let fx = if bank == 0 { &mut u.p.fxmap.pad1[i] } else { &mut u.p.fxmap.pad2[i] };
                    ui.vertical(|ui| {
                        ui.label(RichText::new(format!("pad {}", i + 1)).small().color(DIM));
                        ch |= pick(ui, if bank == 0 { ("p1", i) } else { ("p2", i) }, fx);
                    });
                    if i % 4 == 3 {
                        ui.end_row();
                    }
                }
            });
        }
        ui.add_space(4.0);
        ui.label(RichText::new("BEAT FX").font(bebas(17.0)));
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("agora:").small().color(DIM));
            let n = u.p.fxmap.beat.len();
            for i in 0..n {
                let f = u.p.fxmap.beat[i];
                if ui.selectable_label(u.p.fxmap.beat_cur == i, f.label()).on_hover_text(f.visual()).clicked() {
                    u.p.fxmap.beat_cur = i;
                    ch = true;
                }
            }
        });
        ui.label(RichText::new("Clique no Beat FX que está aceso no Rekordbox. O FX SELECT da FLX4 não troca o visual; para trocar pela controladora, gire o MIC LEVEL (se ele não mandar MIDI, use Aprender no mapa da FLX4).").small().color(DIM));
        ui.add_space(4.0);
        ui.label(RichText::new("KNOB DE FILTRO (SOUND COLOR FX)").font(bebas(17.0)));
        ui.horizontal_wrapped(|ui| {
            for c in pulso_core::fxmap::ColorFx::ALL {
                if ui.selectable_label(u.p.fxmap.color == c, c.label()).on_hover_text(c.as_sound().visual()).clicked() {
                    u.p.fxmap.color = c;
                    ch = true;
                }
            }
        });
        ui.label(RichText::new("O mesmo efeito escolhido no Rekordbox para o knob CFX de cada canal; o knob controla a força.").small().color(DIM));
        ch |= ui
            .checkbox(&mut u.p.fxmap.jog, "Jog mexe na imagem (giro e empurrão)")
            .on_hover_text("Desligado, o jog só serve para o som.")
            .changed();
        ui.horizontal(|ui| {
            ui.label("força dos efeitos");
            ch |= ui.add(egui::Slider::new(&mut u.p.fxmap.strength, 0.0..=1.5).show_value(false)).changed();
        });
        if ch {
            u.changed = true;
        }
    });
}

/// Playlist do set: XML do Rekordbox, faixa atual, tema e energia por faixa,
/// sugestões de próxima faixa.
fn set_section(ui: &mut egui::Ui, u: &mut UiCtx) {
    use pulso_core::library::Pref;
    let loaded = u.set.loaded;
    section(ui, "Playlist do set", loaded, |ui| {
        if !loaded {
            ui.label(RichText::new("No Rekordbox: Arquivo → Exportar coleção em formato XML. Importe aqui para escolher tema e energia por faixa e receber sugestões da próxima. Só leitura: nada muda no Rekordbox.").small().color(DIM));
        }
        ui.horizontal(|ui| {
            if ui.button(if loaded { "Reimportar XML" } else { "Importar XML do Rekordbox" }).clicked() {
                u.actions.push(Action::SetImport);
            }
            if loaded {
                let cur = if u.p.set.playlist.is_empty() { "escolha a playlist…".to_string() } else { u.p.set.playlist.clone() };
                egui::ComboBox::from_id_salt("playlist").selected_text(cur).width(180.0).height(320.0).show_ui(ui, |ui| {
                    for n in &u.set.playlists {
                        if ui.selectable_label(*n == u.p.set.playlist, n).clicked() {
                            u.actions.push(Action::SetPlaylist(n.clone()));
                        }
                    }
                });
            }
        });
        if u.set.rows.is_empty() {
            return;
        }
        // padrão da playlist inteira
        let mut pl = u.set.pl_pref.clone();
        let mut pl_ch = false;
        ui.horizontal(|ui| {
            ui.label(RichText::new("padrão da playlist:").small().color(DIM));
            pl_ch |= ui.add(egui::TextEdit::singleline(&mut pl.genre).hint_text("gênero").desired_width(80.0)).changed();
            pl_ch |= theme_pick(ui, "pl-tema", &mut pl.theme);
            pl_ch |= energy_pick(ui, &mut pl.energy);
        });
        if pl_ch {
            u.actions.push(Action::SetPlaylistPref(pl));
        }
        ui.horizontal(|ui| {
            if ui.button("◀ faixa").clicked() && u.set.cur > 0 {
                u.actions.push(Action::SetTrack(u.set.cur - 1));
            }
            if ui.button("próxima ▶").clicked() {
                u.actions.push(Action::SetTrack(u.set.cur + 1));
            }
            ui.label(RichText::new("a FLX4 não troca faixa nem tema (efeito só no MIC LEVEL)").small().color(DIM));
        });
        ui.horizontal(|ui| {
            let t = if u.set.cur_memory { "atualizar visual desta faixa" } else { "lembrar visual desta faixa" };
            if ui.button(t).on_hover_text("Guarda o tema, os ajustes e o estilo de agora; quando a faixa voltar a tocar, o visual volta igual.").clicked() {
                u.actions.push(Action::MemorySave(true));
            }
            if u.set.cur_memory && ui.small_button("esquecer").clicked() {
                u.actions.push(Action::MemorySave(false));
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("ordenar por energia:").small().color(DIM));
            for c in pulso_core::library::Curve::ALL {
                if ui.small_button(c.label()).on_hover_text("Reordena a playlist seguindo a curva de energia, emendando BPM e tom. Defina a energia das faixas antes.").clicked() {
                    u.actions.push(Action::SetOrder(c));
                }
            }
            if ui.small_button("ordem do Rekordbox").clicked() {
                u.actions.push(Action::SetOrderReset);
            }
            match u.set.analysing {
                Some((d, t)) => {
                    ui.label(RichText::new(format!("analisando {d}/{t}…")).small().color(LIL));
                }
                None => {
                    if ui.small_button("analisar playlist").on_hover_text("Mede energia e tom de cada arquivo (no seu computador, ~0,5 s por faixa). Entram como sugestão; o que você definir à mão vale mais.").clicked() {
                        u.actions.push(Action::SetAnalyze);
                    }
                }
            }
            if ui.small_button("exportar M3U8").on_hover_text("Salva a ordem como playlist para importar no Rekordbox (cria uma playlist nova; nada muda na coleção).").clicked() {
                u.actions.push(Action::SetExport);
            }
        });
        if !u.set.suggestions.is_empty() {
            ui.label(RichText::new("PRÓXIMA FAIXA").font(bebas(16.0)).color(LIL));
            for (intent, name, why, idx) in &u.set.suggestions {
                ui.horizontal_wrapped(|ui| {
                    if ui.small_button(*intent).on_hover_text("ir para esta faixa").clicked() {
                        if let Some(i) = idx {
                            u.actions.push(Action::SetTrack(*i));
                        }
                    }
                    ui.label(RichText::new(name).strong());
                    ui.label(RichText::new(why).small().color(DIM));
                });
            }
        }
        egui::ScrollArea::vertical().id_salt("set-lista").max_height(240.0).show(ui, |ui| {
            for (i, r) in u.set.rows.iter().enumerate() {
                let cur = i == u.set.cur;
                let played = u.set.played.contains(&r.id);
                ui.horizontal(|ui| {
                    let mark = if cur { "▶" } else if played { "·" } else { " " };
                    let t = RichText::new(format!("{mark} {:>2} {}", i + 1, r.name)).color(if cur { Color32::WHITE } else if played { DIM } else { INK });
                    if ui.add(egui::Label::new(if cur { t.strong() } else { t }).truncate().sense(egui::Sense::click())).on_hover_text(format!("{} — {}\nclique: tocar agora", r.name, r.artist)).clicked() {
                        u.actions.push(Action::SetTrack(i));
                    }
                });
                ui.horizontal(|ui| {
                    ui.add_space(22.0);
                    let key = match pulso_core::library::camelot(&r.key) {
                        Some((n, m)) => format!("{n}{}", if m { "A" } else { "B" }),
                        None => pulso_core::library::camelot(&r.auto_key).map(|(n, m)| format!("~{n}{}", if m { "A" } else { "B" })).unwrap_or_else(|| "—".into()),
                    };
                    let key = if r.auto_energy > 0 && r.pref.energy == 0 { format!("{key} · energia ~{}", r.auto_energy) } else { key };
                    ui.label(RichText::new(format!("{:.0} BPM · {key}{}", r.bpm, if r.missing { " · arquivo ausente" } else { "" })).small().color(DIM));
                    let mut p: Pref = r.pref.clone();
                    let mut ch = false;
                    let hint = if r.genre_rb.is_empty() { "gênero".to_string() } else { r.genre_rb.clone() };
                    ch |= ui.add(egui::TextEdit::singleline(&mut p.genre).hint_text(hint).desired_width(70.0)).changed();
                    ch |= theme_pick(ui, &format!("t{i}"), &mut p.theme);
                    ch |= energy_pick(ui, &mut p.energy);
                    if ch {
                        u.actions.push(Action::SetPref(r.id.clone(), p));
                    }
                });
            }
        });
    });
}

fn theme_pick(ui: &mut egui::Ui, id: impl std::hash::Hash, key: &mut String) -> bool {
    let mut ch = false;
    let cur = ThemeId::from_key(key).map(|t| t.def().name).unwrap_or("tema");
    egui::ComboBox::from_id_salt(id).selected_text(RichText::new(cur).small()).width(88.0).show_ui(ui, |ui| {
        if ui.selectable_label(key.is_empty(), "(não muda)").clicked() {
            key.clear();
            ch = true;
        }
        for t in ORDER {
            if ui.selectable_label(*key == t.key(), t.def().name).clicked() {
                *key = t.key().to_string();
                ch = true;
            }
        }
    });
    ch
}

fn energy_pick(ui: &mut egui::Ui, e: &mut u8) -> bool {
    let mut v = *e as i32;
    let r = ui.add(egui::DragValue::new(&mut v).range(0..=10).prefix("energia ").custom_formatter(|n, _| if n < 0.5 { "—".into() } else { format!("{n:.0}") }));
    if r.changed() {
        *e = v.clamp(0, 10) as u8;
        return true;
    }
    false
}

/// Perfis: o jeito do DJ salvo com nome e como código para compartilhar.
fn profiles_section(ui: &mut egui::Ui, u: &mut UiCtx) {
    use pulso_core::share;
    section(ui, "Meu perfil", true, |ui| {
        ui.label(RichText::new("Perfil = tema e ajustes, estilo, efeitos dos pads, plano das câmeras, blocos e transições. Áudio, telas e webcams ficam de fora.").small().color(DIM));
        let id_n = egui::Id::new("perfil-nome");
        let id_c = egui::Id::new("perfil-codigo");
        let mut nome: String = ui.ctx().data(|d| d.get_temp(id_n)).unwrap_or_default();
        let mut code: String = ui.ctx().data(|d| d.get_temp(id_c)).unwrap_or_default();
        let list = share::list_profiles();
        if !list.is_empty() {
            ui.horizontal_wrapped(|ui| {
                for n in &list {
                    let r = ui.button(n).on_hover_text("Clique: carregar · botão direito: apagar");
                    if r.clicked() {
                        match share::load_profile(n) {
                            Ok(p) => u.actions.push(Action::ProfileApply(Box::new(p))),
                            Err(e) => u.actions.push(Action::Msg(format!("Não consegui abrir o perfil: {e}"))),
                        }
                    }
                    r.context_menu(|ui| {
                        if ui.button(format!("Apagar \"{n}\"")).clicked() {
                            share::delete_profile(n);
                            ui.close();
                        }
                    });
                }
            });
        }
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut nome).hint_text("nome do perfil (ex.: galpão escuro)").desired_width(200.0));
            if ui.add_enabled(!nome.trim().is_empty(), egui::Button::new("Salvar perfil")).clicked() {
                let pr = share::Profile::from_params(u.p, &nome);
                u.actions.push(Action::Msg(match share::save_profile(&pr) {
                    Ok(()) => format!("Perfil \"{}\" salvo.", pr.nome),
                    Err(e) => format!("Não consegui salvar: {e}"),
                }));
            }
        });
        ui.horizontal(|ui| {
            if ui.button("Copiar código do meu jeito").on_hover_text("Copia um texto NQT1:… com o perfil atual. Cole no Discord/WhatsApp para outra pessoa usar.").clicked() {
                let n = if nome.trim().is_empty() { "perfil compartilhado" } else { nome.as_str() };
                ui.ctx().copy_text(share::Profile::from_params(u.p, n).to_code());
                u.actions.push(Action::Msg("Código copiado: cole onde quiser.".into()));
            }
        });
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut code).hint_text("cole aqui um código NQT1:… ou NQT1P:…").desired_width(260.0));
            if ui.add_enabled(!code.trim().is_empty(), egui::Button::new("Usar")).clicked() {
                let c = code.trim();
                if c.starts_with("NQT1P:") {
                    match share::import_preset_code(u.p, c) {
                        Ok((t, n)) => {
                            u.changed = true;
                            u.actions.push(Action::Msg(format!("Preset \"{n}\" entrou no tema {t}.")));
                        }
                        Err(e) => u.actions.push(Action::Msg(e)),
                    }
                } else {
                    match share::Profile::from_code(c) {
                        Ok(p) => u.actions.push(Action::ProfileApply(Box::new(p))),
                        Err(e) => u.actions.push(Action::Msg(e)),
                    }
                }
                code.clear();
            }
        });
        ui.ctx().data_mut(|d| {
            d.insert_temp(id_n, nome);
            d.insert_temp(id_c, code);
        });
    });
}

/// Atualização: versão atual, o que o GitHub tem e o botão de reiniciar.
fn update_section(ui: &mut egui::Ui, u: &mut UiCtx) {
    use crate::update::State;
    section(ui, "Atualização", true, |ui| {
        let v = crate::update::VERSION;
        let line = match &u.update {
            State::Off => format!("versão {v} · verificação desligada"),
            State::Checking => format!("versão {v} · procurando versão nova…"),
            State::UpToDate => format!("versão {v} · você está na mais nova"),
            State::Downloading(n) => format!("versão {v} · baixando a {n}…"),
            State::Ready { version, .. } => format!("versão {v} · a {version} já foi baixada e instala quando você fechar o app"),
            State::Available(n) => format!("versão {v} · a {n} saiu (baixe em github.com/{})", crate::update::REPO),
            State::Error(e) => format!("versão {v} · não deu para verificar ({e})"),
        };
        ui.label(RichText::new(line).small());
        ui.horizontal(|ui| {
            if matches!(u.update, State::Ready { .. }) && ui.button("Reiniciar e atualizar agora").on_hover_text("Fecha (terminando a gravação, se houver), instala e abre de novo.").clicked() {
                u.actions.push(Action::UpdateNow);
            }
            u.changed |= ui.checkbox(&mut u.p.auto_update, "procurar atualização ao abrir").changed();
        });
    });
}

/// Room Mapping: superfícies do quarto (opt-in; desligado não roda nada).
fn mapping_section(ui: &mut egui::Ui, u: &mut UiCtx) {
    section(ui, "Mapping (projetor no quarto)", false, |ui| {
        let mut on = u.p.room.enabled;
        if ui
            .checkbox(&mut on, "ligar mapping")
            .on_hover_text("Projeta o visual em partes do quarto (quadro, porta, cama, teto). Só com projetor ou janela de saída; a gravação não muda. Desligado, não gasta nada.")
            .changed()
        {
            u.p.room.enabled = on;
            if !on && u.map_edit {
                u.actions.push(Action::MapEdit(false));
            }
            u.changed = true;
        }
        if !u.p.room.enabled {
            ui.label(RichText::new("Desenhe superfícies e o projetor mostra o visual só nelas, na perspectiva certa. Máscaras apagam o que não deve ser iluminado (tomada, espelho, rosto).").small().color(DIM));
            return;
        }
        if u.out_monitor.is_none() {
            ui.label(RichText::new("Sem projetor em tela cheia: o mapping aparece na janela de saída.").small().color(Color32::from_rgb(0xff, 0xc2, 0x1f)));
        }
        ui.horizontal(|ui| {
            if ui.button("+ superfície").clicked() {
                let i = u.p.room.add("superfície", false);
                u.actions.push(Action::MapEdit(true));
                let _ = i;
                u.changed = true;
            }
            if ui.button("+ canto 3D").on_hover_text("Teto + parede esquerda + parede direita de uma quina, já coladas. Arraste a quina e as pontas para encaixar: os pontos de encontro andam juntos. As três faces viram um espaço 3D só.").clicked() {
                u.p.room.add_corner();
                u.actions.push(Action::MapEdit(true));
                u.changed = true;
            }
            if ui.button("+ máscara").on_hover_text("Área preta por cima: o projetor não ilumina ali.").clicked() {
                u.p.room.add("máscara", true);
                u.actions.push(Action::MapEdit(true));
                u.changed = true;
            }
            let t = if u.map_edit { "terminar edição" } else { "editar na parede" };
            if ui.selectable_label(u.map_edit, t).on_hover_text("Mostra a grade e os cantos no projetor. Arraste um canto para encaixar na superfície; arraste por dentro para mover a superfície inteira.").clicked() {
                u.actions.push(Action::MapEdit(!u.map_edit));
            }
        });
        let cam_names: Vec<String> = u.cams.iter().map(|c| c.label.clone()).collect();
        let mut del = None;
        for (i, s) in u.p.room.surfaces.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                let sel = u.map_sel == Some(i);
                let mut name = RichText::new(if s.mask { "▪" } else { "▫" });
                if sel {
                    name = name.color(Color32::from_rgb(0xff, 0xc2, 0x1f));
                }
                ui.label(name);
                u.changed |= ui.add(egui::TextEdit::singleline(&mut s.name).desired_width(110.0)).changed();
                if !s.mask {
                    u.changed |= ui.add(egui::Slider::new(&mut s.opacity, 0.0..=1.0).show_value(false)).on_hover_text("brilho desta superfície").changed();
                }
                let mut vis = !s.off;
                if ui.checkbox(&mut vis, "").on_hover_text("mostrar").changed() {
                    s.off = !vis;
                    u.changed = true;
                }
                if ui.small_button("×").on_hover_text("apagar").clicked() {
                    del = Some(i);
                }
            });
            if s.mask {
                continue;
            }
            // fonte e recorte da superfície
            ui.horizontal(|ui| {
                ui.add_space(18.0);
                let label = match s.source.as_str() {
                    "tema" => "visual sem logo".to_string(),
                    "cor" => "cor".to_string(),
                    "teste" => "grade de teste".to_string(),
                    "escada" => "escada de cinza".to_string(),
                    c if c.starts_with("camera:") => format!("câmera {}", &c["camera:".len()..]),
                    c if c.starts_with("tema:") => format!("tema {}", pulso_core::ThemeId::from_key(&c["tema:".len()..]).map(|t| t.def().name).unwrap_or("?")),
                    "tela" => "tela (Rekordbox, experimental)".to_string(),
                    "onda:rgb" => "waveform do master (RGB)".to_string(),
                    "onda:mono" => "waveform do master (cor)".to_string(),
                    "onda:fosforo" => "waveform do master (fósforo)".to_string(),
                    "canto:visual" => "canto: visual dobrado".to_string(),
                    "canto:onda" => "canto: onda da quina".to_string(),
                    "canto:grade" => "canto: grade 3D".to_string(),
                    "canto:tunel" => "canto: túnel".to_string(),
                    "canto:ilusao" => "canto: ilusão (cubo)".to_string(),
                    _ => "visual final".to_string(),
                };
                egui::ComboBox::from_id_salt(("fonte", i)).selected_text(label).width(150.0).show_ui(ui, |ui| {
                    let mut pick = |ui: &mut egui::Ui, key: String, name: &str| {
                        if ui.selectable_label(s.source == key, name).clicked() {
                            s.source = key;
                            u.changed = true;
                        }
                    };
                    if s.p3.is_some() {
                        ui.label(RichText::new("canto 3D (as três faces conversam)").small().color(DIM));
                        pick(ui, "canto:visual".into(), "visual dobrado na quina (contínuo)");
                        pick(ui, "canto:onda".into(), "onda saindo da quina (kick)");
                        pick(ui, "canto:grade".into(), "grade 3D correndo para a quina");
                        pick(ui, "canto:tunel".into(), "túnel em volta da quina");
                        pick(ui, "canto:ilusao".into(), "ilusão: cubo flutuando (ver do ponto de vista)");
                        ui.separator();
                    }
                    pick(ui, "final".into(), "visual final (o mesmo da gravação)");
                    pick(ui, "tema".into(), "visual sem logo");
                    for n in &cam_names {
                        pick(ui, format!("camera:{n}"), &format!("câmera {n}"));
                    }
                    pick(ui, "onda:rgb".into(), "waveform do master (RGB por banda)");
                    pick(ui, "tela".into(), "tela: espelhar região (waveforms do Rekordbox, experimental)");
                    pick(ui, "onda:mono".into(), "waveform do master (uma cor)");
                    pick(ui, "onda:fosforo".into(), "waveform do master (fósforo)");
                    pick(ui, "cor".into(), "cor");
                    pick(ui, "teste".into(), "grade de teste (calibração)");
                    pick(ui, "escada".into(), "escada de cinza (exposição da câmera)");
                    ui.separator();
                    ui.label(RichText::new("outro tema (um por vez, em baixa resolução)").small().color(DIM));
                    for t in pulso_core::ORDER {
                        pick(ui, format!("tema:{}", t.key()), &format!("tema {}", t.def().name));
                    }
                });
                if s.source == "cor" || s.source.starts_with("canto:") || s.source == "onda:mono" {
                    u.changed |= ui.color_edit_button_rgb(&mut s.color).on_hover_text("cor dos efeitos").changed();
                }
                // malha para superfície curva ou torta
                let mt = if s.mesh_n >= 2 { format!("malha {}×{}", s.mesh_n, s.mesh_n) } else { "sem malha".to_string() };
                egui::ComboBox::from_id_salt(("malha", i)).selected_text(mt).width(90.0).show_ui(ui, |ui| {
                    for n in [0u8, 2, 3, 4] {
                        let name = if n == 0 { "sem malha".to_string() } else { format!("malha {n}×{n}") };
                        if ui.selectable_label(s.mesh_n == n || (n == 0 && s.mesh_n < 2), name).on_hover_text("Para cortina, colcha, canto de parede: arraste os pontos da malha no editor (Tab troca de ponto; setas ajustam 1 px, Shift 10 px).").clicked() {
                            s.set_mesh(n);
                            u.changed = true;
                        }
                    }
                });
                if matches!(s.source.as_str(), "final" | "tema") || s.source.starts_with("camera:") {
                    ui.label(RichText::new("recorte").small().color(DIM)).on_hover_text("Parte da imagem nesta superfície (x, y, largura, altura). Ex.: duas superfícies com metades diferentes do mesmo visual.");
                    for k in 0..4 {
                        u.changed |= ui.add(egui::DragValue::new(&mut s.crop[k]).range(0.0..=1.0).speed(0.01).max_decimals(2)).changed();
                    }
                }
            });
        }
        if let Some(i) = del {
            u.p.room.surfaces.remove(i);
            u.changed = true;
        }
        if u.p.room.surfaces.iter().any(|s| s.source == "tela") {
            ui.horizontal(|ui| {
                ui.label(RichText::new("tela").small().color(DIM)).on_hover_text("Espelha uma região da tela (ex.: as waveforms dos decks no Rekordbox). Só funciona com a região visível; mostra tudo o que estiver ali, inclusive nomes de faixa. Experimental.");
                if ui.small_button("pegar o Rekordbox").on_hover_text("Acha a janela do Rekordbox e sugere a faixa das waveforms (ajuste os números se precisar).").clicked() {
                    match crate::screencap::find_rekordbox() {
                        Some(w) => {
                            u.p.room.screen_region = crate::screencap::suggest(w);
                            u.changed = true;
                        }
                        None => u.actions.push(Action::Msg("Rekordbox não encontrado na tela (deixe a janela visível).".into())),
                    }
                }
                for (k, n) in ["x", "y", "largura", "altura"].iter().enumerate() {
                    ui.label(RichText::new(*n).small());
                    u.changed |= ui.add(egui::DragValue::new(&mut u.p.room.screen_region[k]).range(if k < 2 { -8000..=8000 } else { 0..=8000 })).changed();
                }
            });
        }
        if u.p.room.surfaces.iter().any(|s| s.p3.is_some()) {
            ui.horizontal(|ui| {
                ui.label(RichText::new("canto 3D, todas as faces:").small().color(DIM));
                for (k, n) in [("canto:visual", "visual"), ("canto:onda", "onda"), ("canto:grade", "grade"), ("canto:tunel", "túnel"), ("canto:ilusao", "ilusão")] {
                    if ui.small_button(n).clicked() {
                        for s in u.p.room.surfaces.iter_mut().filter(|s| s.p3.is_some()) {
                            s.source = k.into();
                        }
                        u.changed = true;
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new("ponto de vista").small().color(DIM)).on_hover_text("De onde você olha a quina (a ilusão só fecha certinho desse ponto). Unidades: tamanho das paredes. Lado = para a esquerda/direita, altura = negativo é abaixo do teto, distância = quanto à frente da quina.");
                ui.label(RichText::new("lado").small());
                u.changed |= ui.add(egui::DragValue::new(&mut u.p.room.eye[0]).range(-4.0..=0.5).speed(0.02)).changed();
                ui.label(RichText::new("altura").small());
                u.changed |= ui.add(egui::DragValue::new(&mut u.p.room.eye[1]).range(-2.0..=0.0).speed(0.02)).changed();
                ui.label(RichText::new("distância").small());
                u.changed |= ui.add(egui::DragValue::new(&mut u.p.room.eye[2]).range(0.2..=4.0).speed(0.02)).changed();
            });
        }
        // coreografia com a música
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            use pulso_core::choreo::ChoreoMode;
            ui.label(RichText::new("coreografia").small().color(DIM));
            egui::ComboBox::from_id_salt("coreo").selected_text(u.p.room.choreo.label()).width(150.0).show_ui(ui, |ui| {
                for m in ChoreoMode::ALL {
                    let tip = match m {
                        ChoreoMode::Livre => "Brilho fixo em cada superfície.",
                        ChoreoMode::Unissono => "Todas respiram juntas com o kick.",
                        ChoreoMode::Cascata => "A luz anda pelas superfícies na ordem da lista, uma por batida.",
                        ChoreoMode::ChamadaResposta => "1ª, 3ª… no kick; 2ª, 4ª… na caixa.",
                        ChoreoMode::Holofote => "Uma superfície protagonista por vez (troca a cada 8 batidas); as outras quase apagadas.",
                        ChoreoMode::Expandir => "Build-up acende uma a uma; drop acende todas; breakdown volta a uma.",
                        ChoreoMode::TomarSala => "Build-up sobe tudo aos poucos; o drop toma a sala inteira.",
                    };
                    if ui.selectable_label(u.p.room.choreo == m, m.label()).on_hover_text(tip).clicked() {
                        u.p.room.choreo = m;
                        u.changed = true;
                    }
                }
            });
        });
        if u.p.room.choreo != pulso_core::choreo::ChoreoMode::Livre {
            ui.horizontal(|ui| {
                ui.label(RichText::new("intensidade").small().color(DIM));
                u.changed |= ui.add(egui::Slider::new(&mut u.p.room.choreo_amount, 0.0..=1.0).show_value(false)).changed();
                ui.label(RichText::new("brilho mínimo").small().color(DIM));
                u.changed |= ui.add(egui::Slider::new(&mut u.p.room.choreo_floor, 0.0..=0.6).show_value(false)).on_hover_text("A sala nunca apaga abaixo disso.").changed();
            });
        }
        // Dual Director: foco da gravação
        ui.horizontal(|ui| {
            use pulso_core::choreo::{Focus, FocusMode};
            ui.label(RichText::new("foco do vídeo").small().color(DIM));
            for (m, n, tip) in [
                (FocusMode::Auto, "auto", "Groove: o DJ; build-up: os dois; breakdown: o mapping; drop: alterna entre DJ e mapping."),
                (FocusMode::Dj, "DJ", "O vídeo gravado mostra as câmeras; a sala fica como atmosfera."),
                (FocusMode::Equilibrio, "equilíbrio", "Câmeras no vídeo e a sala no máximo."),
                (FocusMode::Mapping, "mapping", "O vídeo gravado mostra o visual sem câmera (o mesmo da parede, sem a correção de perspectiva)."),
            ] {
                if ui.selectable_label(u.p.room.focus == m, n).on_hover_text(tip).clicked() {
                    u.p.room.focus = m;
                    u.changed = true;
                }
            }
            let now = match u.map_focus {
                Focus::Dj => "DJ",
                Focus::Equilibrio => "equilíbrio",
                Focus::Mapping => "mapping",
            };
            ui.label(RichText::new(format!("agora: {now}")).small().color(CH));
        });
        // projeção que respeita a câmera
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("intenção").small().color(DIM));
            for (k, tip) in pulso_core::room::INTENTS {
                let n = match k {
                    "atmosfera" => "atmosfera",
                    "impacto" => "impacto no drop",
                    _ => "foco na câmera",
                };
                if ui.button(n).on_hover_text(tip).clicked() {
                    u.p.room.apply_intent(k);
                    u.changed = true;
                }
            }
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new("brilho máximo").small().color(DIM));
            u.changed |= ui.add(egui::Slider::new(&mut u.p.room.proj_max, 0.2..=1.0).show_value(false)).on_hover_text("Teto de brilho de toda a projeção (o quarto inteiro ilumina; a câmera agradece).").changed();
            u.changed |= ui
                .checkbox(&mut u.p.room.cam_guard, "proteger a exposição da câmera")
                .on_hover_text("Se o rosto, as mãos ou a controladora estouram de luz no vídeo da câmera no ar, a projeção baixa sozinha (até 40%) e volta devagar.")
                .changed();
        });
        let mark_id = egui::Id::new("marcar-regioes");
        let mut marking: bool = ui.ctx().data(|d| d.get_temp(mark_id)).unwrap_or(false);
        ui.horizontal(|ui| {
            if ui
                .selectable_label(marking, "marcar regiões no preview")
                .on_hover_text("Com a câmera que filma o DJ no ar, arraste no preview (à esquerda) um retângulo sobre o rosto, as mãos ou a controladora. A proteção de exposição olha só para essas regiões.")
                .clicked()
            {
                marking = !marking;
            }
            ui.label(RichText::new(if u.p.room.cam_regions.is_empty() { "sem regiões: olha a imagem inteira".to_string() } else { format!("{} região(ões)", u.p.room.cam_regions.len()) }).small().color(DIM));
        });
        ui.ctx().data_mut(|d| d.insert_temp(mark_id, marking));
        let mut del_r = None;
        for (i, r) in u.p.room.cam_regions.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                ui.add_space(18.0);
                u.changed |= ui.add(egui::TextEdit::singleline(&mut r.name).desired_width(120.0)).changed();
                if ui.small_button("×").clicked() {
                    del_r = Some(i);
                }
            });
        }
        if let Some(i) = del_r {
            u.p.room.cam_regions.remove(i);
            u.changed = true;
        }
        // salas salvas
        let id = egui::Id::new("sala-nome");
        let mut nome: String = ui.ctx().data(|d| d.get_temp(id)).unwrap_or_default();
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut nome).hint_text("nome da sala (ex.: quarto)").desired_width(160.0));
            if ui.add_enabled(!nome.trim().is_empty(), egui::Button::new("salvar sala")).clicked() {
                u.actions.push(Action::MapSaveRoom(nome.trim().to_string()));
            }
        });
        ui.ctx().data_mut(|d| d.insert_temp(id, nome));
        let names: Vec<String> = u.p.room.presets.keys().cloned().collect();
        if !names.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("carregar:").small().color(DIM));
                let mut drop = None;
                for n in names {
                    let r = ui.small_button(&n).on_hover_text("botão direito: apagar");
                    if r.clicked() {
                        u.p.room.load_preset(&n);
                        u.changed = true;
                    }
                    r.context_menu(|ui| {
                        if ui.button(format!("Apagar \"{n}\"")).clicked() {
                            drop = Some(n.clone());
                            ui.close();
                        }
                    });
                }
                if let Some(n) = drop {
                    u.p.room.presets.remove(&n);
                    u.changed = true;
                }
            });
        }
    });
}

/// Brilho, contraste e reação à luz do lugar.
fn look_section(ui: &mut egui::Ui, u: &mut UiCtx) {
    section(ui, "Brilho e ambiente", true, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new("ambiente:").small().color(DIM));
            for (m, n, tip) in [
                ("auto", "automático", "Lê a luz do lugar pelas câmeras: escuro tira o excesso de brilho, claro aumenta brilho, contraste e cor."),
                ("escuro", "pista escura", "Festa no escuro: visual menos estourado."),
                ("claro", "lugar claro", "Dia, luz acesa, ao ar livre: mais brilho e contraste."),
                ("neutro", "neutro", "Sem ajuste de ambiente, só o seu."),
            ] {
                if ui.selectable_label(u.p.look.ambiente == m, n).on_hover_text(tip).clicked() {
                    u.p.look.ambiente = m.into();
                    u.changed = true;
                }
            }
        });
        egui::Grid::new("look").num_columns(2).spacing([10.0, 2.0]).show(ui, |ui| {
            let l = &mut u.p.look;
            let mut ch = false;
            ui.label("brilho");
            ch |= ui.add(egui::Slider::new(&mut l.brilho, -0.3..=0.3).show_value(false)).changed();
            ui.end_row();
            ui.label("contraste");
            ch |= ui.add(egui::Slider::new(&mut l.contraste, 0.6..=1.6).show_value(false)).changed();
            ui.end_row();
            ui.label("saturação");
            ch |= ui.add(egui::Slider::new(&mut l.saturacao, 0.0..=1.6).show_value(false)).changed();
            ui.end_row();
            ui.label("gama");
            ch |= ui.add(egui::Slider::new(&mut l.gama, 0.6..=1.6).show_value(false)).changed();
            ui.end_row();
            u.changed |= ch;
        });
        ui.horizontal(|ui| {
            u.changed |= ui.checkbox(&mut u.p.look.cam_expo, "exposição automática das câmeras").on_hover_text("Clareia a imagem escura da câmera na festa e segura a imagem estourada.").changed();
            if ui.small_button("zerar").clicked() {
                let a = u.p.look.ambiente.clone();
                u.p.look = Default::default();
                u.p.look.ambiente = a;
                u.changed = true;
            }
        });
    });
}

/// Logo por cima do visual: nada, escudo NQT ou o PNG do DJ.
fn overlay_section(ui: &mut egui::Ui, u: &mut UiCtx) {
    section(ui, "Spectral (visão de máquina)", false, |ui| {
        ui.label(RichText::new("Tema Spectral: corpos em lilás, caixas com rótulo e esqueleto. Funciona sem IA (caixas nas manchas claras, sem número); com a IA instalada, as caixas e o esqueleto são detecções reais, só no seu PC.").small().color(DIM));
        ui.horizontal(|ui| {
            ui.label(RichText::new("nível").small().color(DIM));
            for (k, n, tip) in [("auto", "automático", "IA com esqueleto se estiver instalada e a máquina aguentar; senão só contornos."), ("contorno", "só contornos", "Sem IA."), ("caixas", "caixas (IA)", "Pessoas detectadas, sem esqueleto."), ("pose", "caixas + esqueleto (IA)", "Pessoas e pontos do corpo.")] {
                if ui.selectable_label(u.p.spectral.nivel == k, n).on_hover_text(tip).clicked() {
                    u.p.spectral.nivel = k.into();
                    u.actions.push(Action::VisionRetry);
                    u.changed = true;
                }
            }
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new(&u.vision).small());
            if !u.vision_installed && ui.small_button("baixar IA (~50 MB)").on_hover_text("ONNX Runtime com DirectML (Microsoft, MIT) + modelo RTMO-s (OpenMMLab, Apache-2.0). Roda só no seu PC, nada é enviado.").clicked() {
                u.actions.push(Action::VisionInstall);
            }
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new("estilo").small().color(DIM));
            for (k, n) in [("ghost", "Ghost"), ("vigilancia", "Vigilância"), ("esqueleto", "Esqueleto"), ("cromatico", "Corpo cromático"), ("constelacao", "Constelação")] {
                if ui.selectable_label(u.p.spectral.preset == k, n).clicked() {
                    u.p.spectral.preset = k.into();
                    let s = &mut u.p.spectral;
                    // estilos prontos = combinações das camadas
                    (s.caixas, s.esqueleto, s.densidade, s.isolar, s.isolar_auto, s.constelacao, s.corpo) = match k {
                        "ghost" => (false, false, 0.0, 0.0, false, 0.3, 0.8),
                        "esqueleto" => (false, true, 0.3, 0.0, false, 0.0, 1.0),
                        "cromatico" => (true, false, 0.8, 0.0, true, 0.2, 0.9),
                        "constelacao" => (false, false, 0.2, 0.0, false, 1.0, 0.12),
                        _ => (true, true, 0.6, 0.0, true, 0.5, 0.55),
                    };
                    if let Some(tp) = u.p.store.get_mut("spectral") {
                        tp.solar = if k == "cromatico" { 0.9 } else if k == "ghost" { 0.0 } else { 0.35 };
                    }
                    u.changed = true;
                }
            }
        });
        ui.horizontal(|ui| {
            u.changed |= ui.checkbox(&mut u.p.spectral.caixas, "caixas").changed();
            u.changed |= ui.checkbox(&mut u.p.spectral.esqueleto, "esqueleto").changed();
            u.changed |= ui.checkbox(&mut u.p.spectral.inverter, "inverter luz").on_hover_text("O escuro vira corpo e a parede clara vira fundo preto.").changed();
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new("quantidade de caixas").small().color(DIM));
            u.changed |= ui.add(egui::Slider::new(&mut u.p.spectral.densidade, 0.0..=1.0).show_value(false)).changed();
            ui.label(RichText::new("constelação").small().color(DIM));
            u.changed |= ui.add(egui::Slider::new(&mut u.p.spectral.constelacao, 0.0..=1.0).show_value(false)).on_hover_text("Pontos ligados por linhas dentro dos corpos.").changed();
            ui.label(RichText::new("cortes").small().color(DIM));
            u.changed |= ui.add(egui::Slider::new(&mut u.p.spectral.cortes, 0.0..=1.0).show_value(false)).on_hover_text("Troca de plano a cada 0,1–0,3 s, como no vídeo: só esqueleto, caixa vazia, fluido, preto. Mais rápido com tensão e no drop.").changed();
            ui.label(RichText::new("corpo cheio").small().color(DIM));
            u.changed |= ui.add(egui::Slider::new(&mut u.p.spectral.corpo, 0.0..=1.0).show_value(false)).on_hover_text("Com a constelação: 0 = só a rede, 1 = corpo lilás inteiro.").changed();
        });
        ui.horizontal(|ui| {
            let mut ch = false;
            for (hex, name) in [(&mut u.p.cur.c_b, "fundo"), (&mut u.p.cur.c_m, "corpo / rede"), (&mut u.p.cur.c_h, "detalhe / pontos")] {
                ui.label(RichText::new(name).small().color(DIM));
                color_edit(ui, hex, &mut ch);
            }
            // uma paleta global (aba Estilo) sobrescreve as cores do tema:
            // escolher a cor aqui volta para "a de cada tema"
            if ch && !u.p.style.palette.is_empty() {
                u.p.style.palette.clear();
            }
            if !u.p.style.palette.is_empty() {
                ui.label(RichText::new(format!("(paleta {} no Estilo manda nas cores)", u.p.style.palette)).small().color(DIM));
            }
            u.changed |= ch;
        });
    });
    section(ui, "Logo na tela", true, |ui| {
        ui.horizontal(|ui| {
            for (m, n) in [("nenhum", "nenhum"), ("escudo", "escudo NQT"), ("png", "meu logo (PNG)"), ("onda", "waveform do master")] {
                if ui.selectable_label(u.p.overlay.mode == m, n).clicked() {
                    if m == "png" && u.p.overlay.png.is_empty() {
                        u.actions.push(Action::OverlayPick);
                    } else {
                        u.p.overlay.mode = m.into();
                        u.changed = true;
                    }
                }
            }
            if u.p.overlay.mode == "png" && ui.small_button("trocar arquivo").clicked() {
                u.actions.push(Action::OverlayPick);
            }
        });
        if u.p.overlay.mode == "nenhum" {
            ui.label(RichText::new("Seu nome, a festa ou o coletivo no canto do telão e da gravação. Use PNG com fundo transparente.").small().color(DIM));
            return;
        }
        if u.p.overlay.mode == "onda" {
            ui.horizontal(|ui| {
                ui.label(RichText::new("estilo").small().color(DIM)).on_hover_text("Waveform do som que está saindo (o master), não dos decks separados.");
                for (k, n) in [("", "RGB"), ("mono", "cor do tema"), ("fosforo", "fósforo")] {
                    if ui.selectable_label(u.p.overlay.png == k, n).clicked() {
                        u.p.overlay.png = k.into();
                        u.changed = true;
                    }
                }
            });
        }
        ui.horizontal(|ui| {
            for (c, n) in [("se", "↖"), ("sd", "↗"), ("centro", "centro"), ("ie", "↙"), ("id", "↘")] {
                if ui.selectable_label(u.p.overlay.corner == c, n).clicked() {
                    u.p.overlay.corner = c.into();
                    u.changed = true;
                }
            }
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new("tamanho").small().color(DIM));
            u.changed |= ui.add(egui::Slider::new(&mut u.p.overlay.size, 0.05..=0.5).show_value(false)).changed();
            ui.label(RichText::new("opacidade").small().color(DIM));
            u.changed |= ui.add(egui::Slider::new(&mut u.p.overlay.opacity, 0.1..=1.0).show_value(false)).changed();
        });
    });
}

/// Blocos do set: trechos com estilo e temas próprios, avançando na mão (N),
/// pelo painel ou por tempo.
fn blocks_section(ui: &mut egui::Ui, u: &mut UiCtx) {
    section(ui, "Blocos do set", true, |ui| {
        let mut on = u.p.blocks.enabled;
        if ui.checkbox(&mut on, "Usar blocos (Abertura → Construção → Pico → Encerramento)").on_hover_text("Cada bloco muda o estilo e limita a troca automática aos temas dele. N avança.").changed() {
            u.actions.push(Action::BlocksToggle(on));
        }
        if !u.p.blocks.enabled {
            return;
        }
        ui.horizontal_wrapped(|ui| {
            for i in 0..u.p.blocks.list.len() {
                let cur = i == u.p.blocks.cur;
                let b = egui::Button::new(RichText::new(u.p.blocks.list[i].name.to_uppercase()).font(bebas(18.0)).color(if cur { Color32::BLACK } else { INK })).fill(if cur { INK } else { BG2 });
                if ui.add(b).clicked() {
                    u.actions.push(Action::BlockEnter(i));
                }
            }
        });
        if ui.checkbox(&mut u.p.blocks.by_time, "Avançar sozinho pelo tempo (na virada da frase)").changed() {
            u.changed = true;
        }
        let presets = crate::style::presets();
        let mut ch = false;
        for (i, b) in u.p.blocks.list.iter_mut().enumerate() {
            egui::CollapsingHeader::new(RichText::new(format!("editar · {}", b.name)).small()).id_salt(("bloco", i)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ch |= ui.add(egui::TextEdit::singleline(&mut b.name).desired_width(120.0)).changed();
                    ui.label(RichText::new("min").small().color(DIM));
                    ch |= ui.add(egui::DragValue::new(&mut b.minutes).range(0.0..=180.0).speed(0.5)).changed();
                    egui::ComboBox::from_id_salt(("bloco-estilo", i)).selected_text("estilo…").width(110.0).show_ui(ui, |ui| {
                        for (n, st) in &presets {
                            if ui.selectable_label(b.style == *st, *n).clicked() {
                                b.style = st.clone();
                                ch = true;
                            }
                        }
                    });
                });
                ui.horizontal_wrapped(|ui| {
                    for t in ORDER {
                        let on = b.themes.iter().any(|k| k == t.key());
                        if ui.selectable_label(on, RichText::new(t.def().name).small()).clicked() {
                            if on {
                                b.themes.retain(|k| k != t.key());
                            } else {
                                b.themes.push(t.key().to_string());
                            }
                            ch = true;
                        }
                    }
                });
            });
        }
        if ch {
            u.changed = true;
        }
    });
}

/// Estilo do set: clima, paleta, velocidade, intensidade, densidade, flash.
fn style_section(ui: &mut egui::Ui, u: &mut UiCtx) {
    section(ui, "Estilo do set", true, |ui| {
        ui.horizontal_wrapped(|ui| {
            for (name, st) in crate::style::presets() {
                let on = u.p.style == st;
                if ui.selectable_label(on, RichText::new(name).strong()).clicked() {
                    u.p.style = st;
                    u.changed = true;
                }
            }
        });
        ui.horizontal(|ui| {
            ui.label("Gênero");
            let cur = pulso_core::genre::by_key(&u.p.genre).name;
            egui::ComboBox::from_id_salt("genero").selected_text(cur).width(170.0).show_ui(ui, |ui| {
                for p in pulso_core::genre::PROFILES {
                    if ui.selectable_label(u.p.genre == p.key, p.name).clicked() {
                        u.p.genre = p.key.to_string();
                        u.changed = true;
                    }
                }
            });
            if ui.checkbox(&mut u.p.genre_auto, "pela faixa").on_hover_text("Com a playlist do set, o perfil vem do gênero da faixa, do nome da playlist ou do gênero do Rekordbox.").changed() {
                u.changed = true;
            }
        });
        ui.label(RichText::new(format!("em uso: {}{} · muda o peso do kick e da caixa, a velocidade, o rastro e o ritmo dos cortes (half-time no 140, swing no UKG e no funk)", u.genre_now, if u.genre_from_set { " (da faixa)" } else { "" })).small().color(DIM));
        ui.horizontal(|ui| {
            ui.label("Paleta");
            let cur = if u.p.style.palette.is_empty() { "a de cada tema".to_string() } else { u.p.style.palette.clone() };
            egui::ComboBox::from_id_salt("paleta").selected_text(cur).width(170.0).show_ui(ui, |ui| {
                if ui.selectable_label(u.p.style.palette.is_empty(), "a de cada tema").clicked() {
                    u.p.style.palette.clear();
                    u.changed = true;
                }
                for (n, cols) in crate::style::PALETTES {
                    ui.horizontal(|ui| {
                        for c in cols {
                            let v = hex_rgb(c);
                            let (r, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
                            ui.painter().rect_filled(r, 0.0, Color32::from_rgb((v[0] * 255.0) as u8, (v[1] * 255.0) as u8, (v[2] * 255.0) as u8));
                        }
                        if ui.selectable_label(u.p.style.palette == n, n).clicked() {
                            u.p.style.palette = n.to_string();
                            u.changed = true;
                        }
                    });
                }
            });

        });
        let slider = |ui: &mut egui::Ui, v: &mut f32, r: std::ops::RangeInclusive<f32>, a: &str, b: &str| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(a).small().color(DIM));
                let ch = ui.add(egui::Slider::new(v, r).show_value(false)).changed();
                ui.label(RichText::new(b).small().color(DIM));
                ch
            })
            .inner
        };
        let mut ch = false;
        ch |= slider(ui, &mut u.p.style.clima, -1.0..=1.0, "dark", "colorido");
        ch |= slider(ui, &mut u.p.style.speed, 0.25..=2.0, "hipnótico", "frenético");
        ch |= slider(ui, &mut u.p.style.intensity, 0.0..=2.0, "suave", "pesado");
        ch |= slider(ui, &mut u.p.style.density, 0.0..=2.0, "pouco", "muito");
        ch |= slider(ui, &mut u.p.style.flash, 0.0..=1.0, "sem flash", "flash moderado");
        if ch {
            u.changed = true;
        }
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("mudanças de tema").small().color(DIM));
            for (v, n) in [(0u32, "nunca"), (64, "raras"), (32, "médias"), (16, "frequentes")] {
                if ui.selectable_label(u.p.tr_auto == v, n).clicked() {
                    u.p.tr_auto = v;
                    u.actions.push(Action::TrAutoChanged);
                }
            }
        });
    });
}

/// Câmeras do set: webcams, celulares, papel de cada uma e a direção automática.
fn cams_section(ui: &mut egui::Ui, u: &mut UiCtx) {
    use pulso_core::director::Role;
    section(ui, "Câmeras do set", true, |ui| {
        ui.horizontal(|ui| {
            if ui
                .checkbox(&mut u.p.cams.auto, "Direção automática")
                .on_hover_text("Corta entre as câmeras sempre no tempo 1, pelo papel de cada uma: no groove alterna com calma, no build-up aproxima na controladora, no drop abre no público. Travar (T) segura a câmera; C corta na mão.")
                .changed()
            {
                u.changed = true;
            }
            if !u.cams.is_empty() {
                ui.label(RichText::new(format!("momento: {}", u.moment)).small().color(DIM));
            }
        });
        // plano: quando cada papel entra e o ritmo dos cortes
        egui::Grid::new("plano-cams").spacing([10.0, 2.0]).show(ui, |ui| {
            ui.label(RichText::new("quem entra quando").small().color(DIM));
            for m in pulso_core::director::Moment::ALL {
                ui.label(RichText::new(m.label()).small().color(DIM));
            }
            ui.end_row();
            for r in Role::ALL {
                ui.label(r.label());
                for m in pulso_core::director::Moment::ALL {
                    u.changed |= ui.checkbox(&mut u.p.cams.plan[r.index()][m.index()], "").changed();
                }
                ui.end_row();
            }
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new("ritmo dos cortes").small().color(DIM));
            u.changed |= ui.add(egui::Slider::new(&mut u.p.cams.pace, 2.0..=0.5).show_value(false).text("mais cortes →")).changed();
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new("dinamismo").small().color(DIM));
            u.changed |= ui
                .add(egui::Slider::new(&mut u.p.cams.motion, 0.0..=1.0).show_value(false))
                .on_hover_text("Impulso de zoom em cada corte e movimento lento de câmera entre os cortes. 0 = corte seco e imagem parada.")
                .changed();
        });
        u.changed |= ui
            .checkbox(&mut u.p.cams.spin_secondary, "câmeras não principais podem girar")
            .on_hover_text("A Principal nunca gira (rotação, caleidoscópio, Spiral): é o foco da gravação. Ligue para deixar as outras girarem.")
            .changed();
        if u.cams.is_empty() {
            ui.label(RichText::new("Nenhuma câmera ainda. Adicione a webcam do notebook ou ligue a câmera do celular. Com câmeras, os temas 5–0 (família Câmera) usam a imagem delas.").small().color(DIM));
        }
        for (i, c) in u.cams.iter().enumerate() {
            ui.horizontal(|ui| {
                let (dot, col) = if c.alive { ("●", Color32::from_rgb(0x6c, 0xf0, 0x9a)) } else { ("○", DIM) };
                ui.label(RichText::new(dot).color(col));
                let mut name = RichText::new(format!("{}{}", if c.phone { "cel · " } else { "" }, c.label));
                if c.on_air {
                    name = name.strong().color(Color32::WHITE);
                }
                ui.label(name);
                egui::ComboBox::from_id_salt(("papel", i)).selected_text(c.role.label()).width(110.0).show_ui(ui, |ui| {
                    for r in Role::ALL {
                        if ui.selectable_label(c.role == r, r.label()).clicked() {
                            u.actions.push(Action::CamRole(i, r));
                        }
                    }
                });
                let air = egui::Button::new(RichText::new(if c.on_air { "NO AR" } else { "pôr no ar" }).small().strong()).fill(if c.on_air { Color32::from_rgb(0xff, 0x33, 0x44) } else { Color32::from_white_alpha(14) });
                if ui.add(air).clicked() {
                    u.actions.push(Action::CamCut(i));
                }
                if ui.small_button("×").on_hover_text("tirar esta câmera").clicked() {
                    u.actions.push(Action::CamRemove(i));
                }
            });
            // visual próprio da câmera: lente com intensidade e tema
            ui.horizontal(|ui| {
                ui.add_space(18.0);
                let look = u.p.cams.looks.entry(c.label.clone()).or_default();
                let mut ch = false;
                egui::ComboBox::from_id_salt(("lente", i)).selected_text(pulso_core::params::CamLook::LENSES[(look.lens as usize).min(pulso_core::params::CamLook::LENSES.len() - 1)]).width(120.0).show_ui(ui, |ui| {
                    for (k, n) in pulso_core::params::CamLook::LENSES.iter().enumerate() {
                        if ui.selectable_label(look.lens == k as u8, *n).clicked() {
                            look.lens = k as u8;
                            if look.amount == 0.0 {
                                look.amount = 0.5;
                            }
                            ch = true;
                        }
                    }
                });
                if look.lens > 0 {
                    ch |= ui.add(egui::Slider::new(&mut look.amount, 0.0..=1.0).show_value(false)).on_hover_text("intensidade da lente").changed();
                }
                ch |= theme_pick(ui, ("tema-cam", i), &mut look.theme);
                u.changed |= ch;
            });
        }
        // webcams do notebook ainda não adicionadas
        let free: Vec<String> = u.cameras.iter().filter(|n| !u.cams.iter().any(|c| !c.phone && &c.label == *n)).cloned().collect();
        if !free.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("adicionar:").small().color(DIM));
                for n in free {
                    let role = if u.cams.is_empty() { Role::Principal } else { Role::Ddj };
                    if ui.small_button(format!("+ {n}")).on_hover_text(format!("entra como {}", role.label())).clicked() {
                        u.actions.push(Action::CamAdd(n, role));
                    }
                }
            });
        }
        ui.add_space(4.0);
        match (&u.phone_url, u.qr) {
            (Some(url), qr) => {
                ui.horizontal(|ui| {
                    if let Some(q) = qr {
                        ui.image((q, egui::vec2(132.0, 132.0)));
                    }
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Câmera do celular").strong());
                        ui.label(RichText::new(url).monospace().color(CH));
                        ui.label(RichText::new("1. Celular no mesmo Wi-Fi do notebook.\n2. Aponte a câmera para o QR (ou digite o endereço).\n3. Aceite o aviso de segurança uma vez (o certificado é do próprio NOISQUETA).\n4. Escolha o que o celular filma e toque em LIGAR.\nSe o Windows perguntar, libere o NOISQUETA na rede privada.").small().color(DIM));
                    });
                });
                ui.horizontal(|ui| {
                    let ver = url.replacen("/?k=", "/ver?k=", 1);
                    ui.label(RichText::new("ver o visual no celular:").small().color(DIM));
                    ui.label(RichText::new(&ver).monospace().color(CH));
                    if ui.small_button("copiar").on_hover_text("Abra este endereço no celular (mesmo Wi-Fi) para usar como preview. Toque na tela para tela cheia.").clicked() {
                        ui.ctx().copy_text(ver.clone());
                    }
                });
            }
            (None, _) => {
                if ui.button("Ligar câmera do celular").on_hover_text("Abre uma página no Wi-Fi local para celulares virarem câmeras do set (sem instalar nada).").clicked() {
                    u.actions.push(Action::PhoneStart);
                }
            }
        }
    });
}

/// Controles de emergência do set: Blackout (B), Pânico (P), Travar (T) e Safe Mode.
fn live_controls(ui: &mut egui::Ui, u: &mut UiCtx) {
    ui.horizontal(|ui| {
        let btn = |ui: &mut egui::Ui, txt: &str, on: bool, fill: Color32, tip: &str| {
            let b = egui::Button::new(RichText::new(txt).strong().color(if on { Color32::BLACK } else { Color32::WHITE }))
                .fill(if on { fill } else { Color32::from_white_alpha(14) })
                .min_size(egui::vec2(84.0, 26.0));
            ui.add(b).on_hover_text(tip).clicked()
        };
        if btn(ui, "Blackout (B)", u.blackout, Color32::from_rgb(0xe6, 0xe0, 0xf0), "Escurece a tela em 0,4 s; aperte de novo para voltar.") {
            u.actions.push(Action::Blackout);
        }
        if btn(ui, "Pânico (P)", false, Color32::from_rgb(0xff, 0x33, 0x44), "Tela escura, Safe Mode ligado e trocas automáticas paradas. B traz a imagem de volta.") {
            u.actions.push(Action::Panic);
        }
        if btn(ui, "Travar (T)", u.hold, CH, "Nada muda sozinho (tema, mídia, tema no drop); o visual continua reagindo ao som.") {
            u.actions.push(Action::Hold);
        }
        if btn(ui, "MARCAR (M)", false, Color32::from_rgb(0xff, 0xc2, 0x1f), "Gravando: marca este momento. Depois do set ele vira um corte 9:16 com o momento no meio.") {
            u.actions.push(Action::Mark);
        }
    });
    ui.horizontal(|ui| {
        if ui
            .checkbox(&mut u.p.safety.safe_mode, "Safe Mode")
            .on_hover_text("Até 2 flashes por segundo (em vez de 3), flash e explosão mais fracos, sem strobo. O limitador de flash fica sempre ligado.")
            .changed()
        {
            u.changed = true;
        }
    });
}

fn rec_section(ui: &mut egui::Ui, u: &mut UiCtx) {
    let r = &u.rec;
    let red = Color32::from_rgb(0xff, 0x33, 0x44);
    ui.horizontal(|ui| {
        let (txt, fill) = if r.active { ("PARAR", red) } else { ("REC", Color32::from_rgb(0x55, 0x10, 0x18)) };
        let b = egui::Button::new(RichText::new(format!("      {txt}")).strong().size(16.0).color(Color32::WHITE)).fill(fill).min_size(egui::vec2(120.0, 36.0));
        let resp = ui.add_enabled(u.ffmpeg_ok, b).on_disabled_hover_text("precisa do ffmpeg");
        // símbolo desenhado (a fonte padrão do egui não tem ● nem ■)
        let c = resp.rect.left_center() + egui::vec2(22.0, 0.0);
        if r.active {
            ui.painter().rect_filled(egui::Rect::from_center_size(c, egui::vec2(12.0, 12.0)), 2.0, Color32::WHITE);
        } else {
            ui.painter().circle_filled(c, 7.0, red);
        }
        if resp.clicked() {
            u.actions.push(Action::RecToggle);
        }
        if r.active {
            let s = r.elapsed as u64;
            ui.label(RichText::new(format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)).monospace().size(18.0).color(red));
            ui.label(RichText::new(format!("{:.2} GB", r.bytes as f64 / 1e9)).monospace());
        }
    });
    if r.active {
        if let Some((w, h, fps)) = r.size {
            ui.label(RichText::new(format!("{w}×{h} {fps} fps · {} · {} quadros", r.encoder, r.written)).small().color(DIM));
        }
        let mut line = String::new();
        if let Some(c) = r.cpu {
            line += &format!("CPU {c:.0}%");
        }
        if let Some((g, e)) = r.gpu {
            line += &format!("{}GPU {g:.0}% · encoder {e:.0}%", if line.is_empty() { "" } else { " · " });
        }
        if !line.is_empty() {
            ui.label(RichText::new(line).small().monospace());
        }
        // a partida do encoder sempre perde alguns quadros: só avisa se passar de 2%
        if (r.dropped + r.duplicated) as f64 > (r.written as f64 * 0.02).max(60.0) {
            ui.label(
                RichText::new(format!("{} quadros repetidos para manter o tempo ({} descartados pela gravação)", r.duplicated, r.dropped))
                    .small()
                    .color(Color32::from_rgb(0xff, 0xd6, 0xa0)),
            );
        }
    }
    match &r.finish {
        Some(crate::recorder::Finish::Working(m)) if !r.active && !m.is_empty() => {
            ui.label(RichText::new(m).small().color(CM));
        }
        Some(crate::recorder::Finish::Done(p)) => {
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("✔ {}", p.file_name().map(|n| n.to_string_lossy()).unwrap_or_default())).small().color(CH));
                if ui.small_button("Mostrar na pasta").clicked() {
                    u.actions.push(Action::RecOpenFolder(Some(p.clone())));
                }
            });
        }
        Some(crate::recorder::Finish::Failed(e)) => {
            ui.label(RichText::new(format!("Gravação: {e}")).small().color(Color32::from_rgb(0xff, 0x5a, 0x8a)));
        }
        _ => {}
    }
    for (i, name) in r.partials.iter().enumerate() {
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("Gravação interrompida: {name}")).small().color(Color32::from_rgb(0xff, 0xd6, 0xa0)));
            if ui.small_button("Recuperar").clicked() {
                u.actions.push(Action::RecRecover(i));
            }
        });
    }
    if !r.active {
        egui::CollapsingHeader::new(RichText::new("Opções de gravação").small()).id_salt("recopts").show(ui, |ui| {
            ui.horizontal(|ui| {
                for (h, n) in [(720, "720p"), (1080, "1080p"), (2160, "4K")] {
                    if ui.selectable_label(u.p.rec.height == h, n).clicked() {
                        u.p.rec.height = h;
                        u.changed = true;
                    }
                }
                ui.separator();
                for f in [60, 30] {
                    if ui.selectable_label(u.p.rec.fps == f, format!("{f} fps")).clicked() {
                        u.p.rec.fps = f;
                        u.changed = true;
                    }
                }
                ui.separator();
                for (c, n) in [("h264", "H.264"), ("hevc", "HEVC")] {
                    if ui.selectable_label(u.p.rec.codec == c, n).clicked() {
                        u.p.rec.codec = c.into();
                        u.changed = true;
                    }
                }
            });
            if u.p.rec.height == 2160 {
                ui.label(RichText::new("4K renderiza o visual em 4K durante a gravação: os temas mais pesados ficam no limite dos 60 fps nesta GPU.").small().color(Color32::from_rgb(0xff, 0xd6, 0xa0)));
            }
            if ui.checkbox(&mut u.p.rec.pip, "Webcam em picture-in-picture (só no vídeo gravado)").changed() {
                u.changed = true;
            }
            ui.horizontal(|ui| {
                ui.label("Sincronia do áudio");
                if ui.add(egui::Slider::new(&mut u.p.rec.sync_ms, -200.0..=200.0).suffix(" ms")).on_hover_text("Positivo atrasa o áudio em relação à imagem no MP4 final.").changed() {
                    u.changed = true;
                }
            });
            if ui
                .checkbox(&mut u.p.rec.tracks, "Guardar vídeo e áudio separados também")
                .on_hover_text("Além do MP4, gera \"<nome> - video.mp4\" (só imagem) e \"<nome> - audio.wav\" (som original), para acertar a sincronia em milissegundos num editor.")
                .changed()
            {
                u.changed = true;
            }
            ui.horizontal(|ui| {
                if ui
                    .checkbox(&mut u.p.rec.clips, "Cortes 9:16 dos drops")
                    .on_hover_text("Ao parar, gera até 3 vídeos em pé (Reels, TikTok, Shorts) começando 1,5 s antes de cada drop, mais uma legenda com hashtags.")
                    .changed()
                {
                    u.changed = true;
                }
                if u.p.rec.clips {
                    for s in [15.0f32, 30.0, 60.0] {
                        if ui.selectable_label((u.p.rec.clip_secs - s).abs() < 0.5, format!("{s:.0} s")).clicked() {
                            u.p.rec.clip_secs = s;
                            u.changed = true;
                        }
                    }
                }
            });
            if u.p.rec.clips {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("suas hashtags").small().color(DIM));
                    if ui.add(egui::TextEdit::singleline(&mut u.p.rec.tags).hint_text("#seudj #suafesta").desired_width(220.0)).changed() {
                        u.changed = true;
                    }
                });
            }
            ui.horizontal(|ui| {
                ui.label(RichText::new(&r.folder).small().color(DIM));
                if ui.small_button("Mudar pasta").clicked() {
                    u.actions.push(Action::RecPickFolder);
                }
                if ui.small_button("Abrir").clicked() {
                    u.actions.push(Action::RecOpenFolder(None));
                }
            });
            ui.label(RichText::new("Grava o visual sem a interface e o áudio da fonte escolhida (o master). Funciona mesmo sem projetor. Durante a gravação o visual é renderizado na resolução escolhida.").small().color(DIM));
        });
    }
}

/// Uma mídia na lista do painel.
pub struct MediaRow {
    pub name: String,
    pub kind: &'static str,
    pub tex: Option<egui::TextureId>,
    pub current: bool,
}

pub enum Action {
    VisionInstall,
    VisionRetry,
    SetSource(Source),
    RefreshDevices,
    SetTheme(ThemeId),
    TrAutoChanged,
    MidiRescan,
    MidiExport,
    MidiImport,
    XfChanged,
    /// Esquecer o mapeamento aprendido do controle.
    Forget(usize),
    ResetTheme,
    OpenMedia,
    MediaSelect(usize),
    MediaRemove(usize),
    MediaStep(i64),
    /// Abrir/selecionar a webcam (None = a da config ou a primeira).
    Webcam(Option<String>),
    RefreshCameras,
    SetMonitor(String),
    ToggleFullscreen,
    KeepAwake,
    RecToggle,
    PresetSave(String),
    PresetApply(String),
    PresetDelete(String),
    PresetExport,
    PresetImport,
    RecRecover(usize),
    RecPickFolder,
    /// Abrir a pasta das gravações (com o arquivo selecionado, se houver).
    RecOpenFolder(Option<std::path::PathBuf>),
    QualityChanged,
    Blackout,
    Panic,
    Hold,
    CamAdd(String, pulso_core::director::Role),
    CamRemove(usize),
    CamRole(usize, pulso_core::director::Role),
    CamCut(usize),
    PhoneStart,
    BlockEnter(usize),
    BlocksToggle(bool),
    SetOrder(pulso_core::library::Curve),
    SetOrderReset,
    SetExport,
    SetAnalyze,
    OverlayPick,
    PhraseSync,
    UpdateNow,
    MapEdit(bool),
    MapSaveRoom(String),
    Mark,
    CamsReopen,
    OutputMode(String),
    ProfileApply(Box<pulso_core::share::Profile>),
    Msg(String),
    MemorySave(bool),
    SetImport,
    SetPlaylist(String),
    SetTrack(usize),
    SetPref(String, pulso_core::library::Pref),
    SetPlaylistPref(pulso_core::library::Pref),
}

/// Uma faixa da playlist do set, para o painel.
pub struct SetRow {
    pub id: String,
    pub name: String,
    pub artist: String,
    pub bpm: f32,
    pub key: String,
    pub genre_rb: String,
    pub pref: pulso_core::library::Pref,
    pub missing: bool,
    /// Energia e tom estimados pela análise (0 / vazio = sem análise).
    pub auto_energy: u8,
    pub auto_key: String,
}

pub struct SetUi {
    pub loaded: bool,
    pub playlists: Vec<String>,
    pub rows: Vec<SetRow>,
    pub cur: usize,
    /// A faixa atual tem visual guardado.
    pub cur_memory: bool,
    pub played: Vec<String>,
    pub pl_pref: pulso_core::library::Pref,
    /// Análise em andamento: (feitas, total).
    pub analysing: Option<(usize, usize)>,
    /// (intenção, faixa, porquê)
    pub suggestions: Vec<(&'static str, String, String, Option<usize>)>,
}

/// Uma câmera do set, para o painel.
pub struct CamRow {
    pub label: String,
    pub role: pulso_core::director::Role,
    pub alive: bool,
    pub phone: bool,
    pub on_air: bool,
}

pub struct UiCtx<'a> {
    /// Editor do mapping ligado e superfície selecionada.
    pub map_edit: bool,
    pub map_sel: Option<usize>,
    /// Foco atual da gravação escolhido pelo Dual Director.
    pub map_focus: pulso_core::choreo::Focus,
    pub update: crate::update::State,
    pub p: &'a mut Params,
    pub sig: &'a Signals,
    pub status: &'a AudioStatus,
    pub devices: &'a [DeviceInfo],
    pub monitors: &'a [MonInfo],
    pub out_monitor: Option<&'a str>,
    pub preview: egui::TextureId,
    pub preview_aspect: f32,
    pub stats: Stats,
    pub media: Vec<MediaRow>,
    pub rec: RecUi,
    /// Texto do campo "nome do preset".
    pub preset_name: &'a mut String,
    pub media_error: Option<&'a str>,
    pub cameras: &'a [String],
    pub ffmpeg_ok: bool,
    pub show_panel: bool,
    pub tr_info: String,
    /// Tema esperando o kick (botão tracejado no web).
    pub pending: Option<ThemeId>,
    pub ctl: &'a mut Controller,
    pub li: pulso_link::LinkInfo,
    /// O executável foi compilado com o Ableton Link.
    pub link_built: bool,
    pub midi_status: &'a str,
    pub midi_error: Option<&'a str>,
    pub show_map: &'a mut bool,
    pub sel_ctl: &'a mut Option<usize>,
    pub msg: &'a str,
    pub gpu: &'a str,
    pub actions: Vec<Action>,
    pub changed: bool,
    /// Blackout pedido e HOLD (travado).
    pub blackout: bool,
    pub hold: bool,
    pub cams: Vec<CamRow>,
    pub phone_url: Option<String>,
    pub qr: Option<egui::TextureId>,
    /// Momento da música para a direção (Groove, Build-up…).
    pub moment: &'static str,
    pub set: SetUi,
    /// Perfil de gênero em uso (nome) e se veio da faixa/playlist.
    pub genre_now: &'static str,
    pub genre_from_set: bool,
    /// Tema Spectral: linha de estado da IA e se ela está instalada.
    pub vision: String,
    pub vision_installed: bool,
}

const CB: Color32 = Color32::from_rgb(0xff, 0x2b, 0xd6);
const CM: Color32 = Color32::from_rgb(0xff, 0xc2, 0x1f);
const CH: Color32 = Color32::from_rgb(0x22, 0xe6, 0xff);
const DIM: Color32 = Color32::from_rgb(0x9a, 0x9a, 0x9a);

fn band_color(b: &str) -> Color32 {
    match b {
        "grave" => CB,
        "médio" => CM,
        "agudo" => CH,
        _ => DIM,
    }
}

// identidade NOISQUETA (camisa): preto, branco, xadrez; vermelho só no REC
const INK: Color32 = Color32::from_rgb(0xee, 0xee, 0xee);
const LIL: Color32 = Color32::from_rgb(0xff, 0xff, 0xff);
const BG: Color32 = Color32::from_rgb(0x07, 0x07, 0x07);
const BG2: Color32 = Color32::from_rgb(0x14, 0x14, 0x14);
const LINE: Color32 = Color32::from_rgb(0x2c, 0x2c, 0x2c);

/// Família "bebas" (títulos) e "marca" (pixo do logo).
fn bebas(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name("bebas".into()))
}

pub fn style(ctx: &egui::Context) {
    // fontes livres embutidas (OFL/Apache, licenças em assets/fonts); as
    // padrão do egui ficam atrás para símbolos que estas não têm
    let mut fonts = egui::FontDefinitions::default();
    let add = |f: &mut egui::FontDefinitions, name: &str, data: &'static [u8]| {
        f.font_data.insert(name.into(), std::sync::Arc::new(egui::FontData::from_static(data)));
    };
    add(&mut fonts, "grotesk", include_bytes!("../assets/fonts/SpaceGrotesk.ttf"));
    add(&mut fonts, "mono", include_bytes!("../assets/fonts/SpaceMono-Regular.ttf"));
    add(&mut fonts, "bebas", include_bytes!("../assets/fonts/BebasNeue-Regular.ttf"));

    fonts.families.entry(egui::FontFamily::Proportional).or_default().insert(0, "grotesk".into());
    fonts.families.entry(egui::FontFamily::Monospace).or_default().insert(0, "mono".into());
    let fallback = fonts.families[&egui::FontFamily::Proportional].clone();
    for (fam, first) in [("bebas", "bebas")] {
        let mut v = vec![first.to_string()];
        v.extend(fallback.iter().filter(|x| x.as_str() != first).cloned());
        fonts.families.insert(egui::FontFamily::Name(fam.into()), v);
    }
    ctx.set_fonts(fonts);

    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = BG;
    v.extreme_bg_color = Color32::from_rgb(0x05, 0x06, 0x06);
    v.faint_bg_color = BG2;
    v.override_text_color = None;
    v.hyperlink_color = LIL;
    v.selection.bg_fill = Color32::from_rgb(0x44, 0x44, 0x44);
    v.selection.stroke = egui::Stroke::new(1.0_f32, Color32::WHITE);
    v.window_stroke = egui::Stroke::new(1.0_f32, LINE);
    let r = egui::CornerRadius::same(1);
    for (w, fill, stroke) in [
        (&mut v.widgets.noninteractive, BG, LINE),
        (&mut v.widgets.inactive, BG2, LINE),
        (&mut v.widgets.hovered, Color32::from_rgb(0x22, 0x22, 0x22), LIL),
        (&mut v.widgets.active, Color32::from_rgb(0x30, 0x30, 0x30), LIL),
        (&mut v.widgets.open, BG2, LIL),
    ] {
        w.corner_radius = r;
        w.bg_fill = fill;
        w.weak_bg_fill = fill;
        w.bg_stroke = egui::Stroke::new(1.0_f32, stroke);
    }
    v.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, INK);
    v.widgets.inactive.fg_stroke = egui::Stroke::new(1.0_f32, INK);
    v.widgets.hovered.fg_stroke = egui::Stroke::new(1.0_f32, Color32::WHITE);
    v.widgets.active.fg_stroke = egui::Stroke::new(1.0_f32, Color32::WHITE);
    v.slider_trailing_fill = true;
    ctx.set_visuals(v);
    ctx.style_mut(|s| {
        s.spacing.slider_width = 190.0;
        s.spacing.item_spacing = egui::vec2(8.0, 6.0);
        s.spacing.button_padding = egui::vec2(8.0, 4.0);
    });
}


/// Escudo do NQT (assets/escudo.png) com as cores invertidas: traço branco
/// no preto, como num app escuro. Recortado no próprio desenho.
fn shield(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let id = egui::Id::new("escudo-tex");
    if let Some(t) = ctx.data(|d| d.get_temp::<Option<egui::TextureHandle>>(id)) {
        return t;
    }
    let tex = image::load_from_memory(include_bytes!("../assets/escudo.png")).ok().map(|img| {
        let img = img.to_rgba8();
        let (w, h) = img.dimensions();
        let dark = |p: &image::Rgba<u8>| p[3] > 128 && (p[0] as u32 + p[1] as u32 + p[2] as u32) < 384;
        let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
        for (x, y, p) in img.enumerate_pixels() {
            if dark(p) {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
            }
        }
        if x1 <= x0 || y1 <= y0 {
            (x0, y0, x1, y1) = (0, 0, w - 1, h - 1);
        }
        let (cw, ch) = (x1 - x0 + 1, y1 - y0 + 1);
        let mut px = Vec::with_capacity((cw * ch * 4) as usize);
        for y in y0..=y1 {
            for x in x0..=x1 {
                let p = img.get_pixel(x, y);
                // invertido; o fundo branco vira transparente fora do desenho
                let l = (p[0] as u32 + p[1] as u32 + p[2] as u32) / 3;
                let a = if p[3] < 10 { 0 } else { 255 };
                px.extend_from_slice(&[255 - p[0], 255 - p[1], 255 - p[2], if l > 250 { a.min(255) } else { a }]);
            }
        }
        ctx.load_texture("escudo", egui::ColorImage::from_rgba_unmultiplied([cw as usize, ch as usize], &px), egui::TextureOptions::LINEAR)
    });
    ctx.data_mut(|d| d.insert_temp(id, tex.clone()));
    tex
}

/// Faixa xadrez das mangas da camisa, como divisor.
fn checker(ui: &mut egui::Ui, h: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), h), egui::Sense::hover());
    let p = ui.painter();
    let n = (rect.width() / h).ceil() as i32;
    for i in 0..n {
        if i % 2 == 0 {
            let x = rect.left() + i as f32 * h;
            p.rect_filled(egui::Rect::from_min_size(egui::pos2(x, rect.top()), egui::vec2(h.min(rect.right() - x), h)), 0.0, INK);
        }
    }
}

/// Cabeçalho: escudo + NOISQUETA.
fn logo(ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        if let Some(t) = shield(ui.ctx()) {
            let s = t.size_vec2();
            let h = 54.0;
            ui.add(egui::Image::new((t.id(), egui::vec2(h * s.x / s.y, h))));
        }
        ui.vertical(|ui| {
            ui.add_space(6.0);
            ui.label(RichText::new("NOISQUETA").font(bebas(34.0)).color(INK));
            ui.label(RichText::new("VJ AUTOMÁTICO · NQT").font(egui::FontId::monospace(10.0)).color(DIM));
        });
    });
    ui.add_space(4.0);
    checker(ui, 6.0);
}
fn meter(ui: &mut egui::Ui, label: &str, v: f32, color: Color32) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).strong());
        let w = ui.available_width() - 40.0;
        let (rect, _) = ui.allocate_exact_size(egui::vec2(w.max(40.0), 10.0), egui::Sense::hover());
        let pnt = ui.painter();
        pnt.rect_filled(rect, 5.0, Color32::from_white_alpha(20));
        let mut r = rect;
        r.set_width(rect.width() * (v / 1.2).clamp(0.0, 1.0));
        pnt.rect_filled(r, 5.0, color);
        ui.label(RichText::new(format!("{:>3}", (v.min(1.0) * 100.0).round() as i32)).monospace().color(DIM));
    });
}

fn color_edit(ui: &mut egui::Ui, hex: &mut String, changed: &mut bool) -> Color32 {
    let c = hex_rgb(hex);
    let mut rgb = [(c[0] * 255.0) as u8, (c[1] * 255.0) as u8, (c[2] * 255.0) as u8];
    if egui::color_picker::color_edit_button_srgb(ui, &mut rgb).changed() {
        *hex = rgb_hex([rgb[0] as f32 / 255.0, rgb[1] as f32 / 255.0, rgb[2] as f32 / 255.0]);
        *changed = true;
    }
    Color32::from_rgb(rgb[0], rgb[1], rgb[2])
}

pub fn draw(ctx: &egui::Context, u: &mut UiCtx) {
    if *u.show_map {
        flx_window(ctx, u);
    }
    if u.show_panel {
        let w = (ctx.content_rect().width() * 0.5).clamp(440.0, 760.0);
        egui::SidePanel::right("painel").default_width(w).min_width(420.0).max_width(ctx.content_rect().width() * 0.7).resizable(true).show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| panel(ui, u));
        });
    }
    egui::CentralPanel::default().frame(egui::Frame::NONE.fill(Color32::from_rgb(4, 5, 5))).show(ctx, |ui| {
        let avail = ui.available_size();
        let (mut w, mut h) = (avail.x, avail.x / u.preview_aspect.max(0.1));
        if h > avail.y - 64.0 {
            h = avail.y - 64.0;
            w = h * u.preview_aspect;
        }
        ui.vertical_centered(|ui| {
            ui.add_space(4.0);
            let marking: bool = ui.ctx().data(|d| d.get_temp(egui::Id::new("marcar-regioes"))).unwrap_or(false) && u.p.room.enabled;
            let img = egui::Image::new((u.preview, egui::vec2(w.max(16.0), h.max(9.0))));
            let resp = if marking { ui.add(img.sense(egui::Sense::drag())) } else { ui.add(img) };
            if marking || (u.p.room.enabled && !u.p.room.cam_regions.is_empty()) {
                let r = resp.rect;
                let to_screen = |q: [f32; 4]| egui::Rect::from_min_size(r.min + egui::vec2(q[0] * r.width(), q[1] * r.height()), egui::vec2(q[2] * r.width(), q[3] * r.height()));
                let paint = ui.painter_at(r);
                for reg in &u.p.room.cam_regions {
                    let rr = to_screen(reg.rect);
                    paint.rect_stroke(rr, 0.0, egui::Stroke::new(1.5_f32, Color32::from_rgb(0xff, 0xc2, 0x1f)), egui::StrokeKind::Inside);
                    paint.text(rr.left_top() + egui::vec2(4.0, 2.0), egui::Align2::LEFT_TOP, &reg.name, egui::FontId::proportional(12.0), Color32::from_rgb(0xff, 0xc2, 0x1f));
                }
                if marking {
                    let id = egui::Id::new("regiao-inicio");
                    let norm = |p: egui::Pos2| [((p.x - r.min.x) / r.width()).clamp(0.0, 1.0), ((p.y - r.min.y) / r.height()).clamp(0.0, 1.0)];
                    if resp.drag_started() {
                        if let Some(p) = resp.interact_pointer_pos() {
                            ui.ctx().data_mut(|d| d.insert_temp(id, norm(p)));
                        }
                    }
                    let start: Option<[f32; 2]> = ui.ctx().data(|d| d.get_temp(id));
                    if let (Some(a), Some(p)) = (start, resp.interact_pointer_pos()) {
                        let b = norm(p);
                        let q = [a[0].min(b[0]), a[1].min(b[1]), (a[0] - b[0]).abs(), (a[1] - b[1]).abs()];
                        if resp.dragged() {
                            paint.rect_stroke(to_screen(q), 0.0, egui::Stroke::new(1.5_f32, Color32::WHITE), egui::StrokeKind::Inside);
                        }
                        if resp.drag_stopped() {
                            if q[2] > 0.02 && q[3] > 0.02 {
                                let n = u.p.room.cam_regions.len() + 1;
                                u.p.room.cam_regions.push(pulso_core::room::CamRegion { name: format!("região {n}"), rect: q });
                                u.changed = true;
                            }
                            ui.ctx().data_mut(|d| d.remove::<[f32; 2]>(id));
                        }
                    }
                }
            }
            status_bar(ui, u);
            let s = u.stats;
            let out = u.out_monitor.map(|m| format!("projetor: {m}")).unwrap_or_else(|| "saída em janela".into());
            ui.label(
                RichText::new(format!(
                    "{:.0} fps · quadro {:.1} ms (pior {:.1}) · {}×{} · {} · {}",
                    s.fps, s.frame_ms, s.worst_ms, s.render_w, s.render_h, out, u.gpu
                ))
                .monospace()
                .color(DIM),
            );
            if !u.msg.is_empty() {
                ui.label(RichText::new(u.msg).color(Color32::from_rgb(0xff, 0xd6, 0xa0)));
            }
        });
    });
}

/// Seção recolhível do painel (o egui lembra aberta/fechada durante a sessão).
/// Abas do painel: cada seção mora numa aba (o resto some, nada fica esmagado).
const TABS: [&str; 6] = ["Ao vivo", "Câmeras", "Set", "Pads e FX", "Visual", "Sistema"];

fn tab_of(title: &str) -> usize {
    match title {
        "Meu perfil" | "Tema" | "Estilo do set" | "Transições" | "Blocos do set" => 0,
        "Logo na tela" | "Spectral (visão de máquina)" | "Brilho e ambiente" | "Mapping (projetor no quarto)" => 4,
        "Câmeras do set" | "Mídias" => 1,
        "Playlist do set" => 2,
        "Efeitos dos pads" | "DDJ-FLX4" => 3,
        "Cores e níveis" | "Efeitos" | "Sensibilidade" | "Build-up e drop (detectados no áudio)" => 4,
        _ => 5,
    }
}

fn cur_tab(ctx: &egui::Context) -> usize {
    ctx.data(|d| d.get_temp(egui::Id::new("aba"))).unwrap_or(0)
}

fn tab_bar(ui: &mut egui::Ui) {
    let cur = cur_tab(ui.ctx());
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for (i, t) in TABS.iter().enumerate() {
            let on = i == cur;
            let b = egui::Button::new(RichText::new(t.to_uppercase()).font(bebas(19.0)).color(if on { Color32::BLACK } else { INK }))
                .fill(if on { INK } else { BG2 })
                .min_size(egui::vec2(0.0, 30.0));
            if ui.add(b).clicked() {
                ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("aba"), i));
            }
        }
    });
    ui.add_space(2.0);
}

fn section(ui: &mut egui::Ui, title: &str, open: bool, f: impl FnOnce(&mut egui::Ui)) {
    if tab_of(title) != cur_tab(ui.ctx()) {
        return;
    }
    let _ = open;
    ui.add_space(4.0);
    egui::CollapsingHeader::new(RichText::new(title.to_uppercase()).font(bebas(21.0)).color(INK)).id_salt(title).default_open(true).show(ui, f);
}

/// Presets do tema atual: escolher, aplicar, salvar com nome, apagar, exportar/importar.
fn presets_ui(ui: &mut egui::Ui, u: &mut UiCtx) {
    let names = pulso_core::presets::names(u.p, u.p.theme_id());
    ui.horizontal(|ui| {
        ui.label(RichText::new("Presets").strong());
        if names.is_empty() {
            ui.label(RichText::new("nenhum ainda para este tema").small().color(DIM));
        }
    });
    if !names.is_empty() {
        ui.horizontal_wrapped(|ui| {
            for n in &names {
                let r = ui.button(n).on_hover_text("Clique: aplicar · botão direito: apagar");
                if r.clicked() {
                    u.actions.push(Action::PresetApply(n.clone()));
                }
                r.context_menu(|ui| {
                    if ui.button(format!("Apagar \"{n}\"")).clicked() {
                        u.actions.push(Action::PresetDelete(n.clone()));
                        ui.close();
                    }
                    if ui.button("Copiar código para compartilhar").clicked() {
                        let key = u.p.theme_id().key();
                        if let Some(np) = u.p.presets.get(key).and_then(|l| l.iter().find(|x| &x.name == n)) {
                            ui.ctx().copy_text(pulso_core::share::preset_code(key, np));
                            u.actions.push(Action::Msg("Código do preset copiado.".into()));
                        }
                        ui.close();
                    }
                    if ui.button("Salvar os ajustes atuais por cima").clicked() {
                        u.actions.push(Action::PresetSave(n.clone()));
                        ui.close();
                    }
                });
            }
        });
    }
    ui.horizontal(|ui| {
        let r = ui.add(egui::TextEdit::singleline(u.preset_name).hint_text("nome do preset (ex.: hard techno)").desired_width(200.0));
        let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if (ui.add_enabled(!u.preset_name.trim().is_empty(), egui::Button::new("Salvar")).clicked() || enter) && !u.preset_name.trim().is_empty() {
            u.actions.push(Action::PresetSave(u.preset_name.trim().to_string()));
        }
    });
    ui.horizontal(|ui| {
        if ui.small_button("Exportar presets").clicked() {
            u.actions.push(Action::PresetExport);
        }
        if ui.small_button("Importar").clicked() {
            u.actions.push(Action::PresetImport);
        }
    });
}

/// Barra de estado sob o preview: o que importa de relance durante o set.
/// O que o modo automático encontrou, em uma linha.
fn auto_line(ui: &mut egui::Ui, a: Option<&pulso_audio::AutoInfo>) {
    use pulso_audio::detect::Reason;
    const OK: Color32 = Color32::from_rgb(0x6c, 0xf0, 0x9a);
    const WARN: Color32 = Color32::from_rgb(0xff, 0xc2, 0x1f);
    let Some(a) = a else {
        ui.label(RichText::new("procurando a saída de áudio…").small().color(DIM));
        return;
    };
    let dev = a.device.as_deref().unwrap_or("—");
    let (txt, col) = match a.reason {
        Some(Reason::Rekordbox) => (format!("Rekordbox tocando em {dev}"), OK),
        _ if a.rekordbox_running => (
            format!("Rekordbox aberto, mas sem saída no Windows: ligue o PC MASTER OUT. Por enquanto: {dev}"),
            WARN,
        ),
        Some(Reason::Playing) => (format!("Rekordbox fechado; usando a saída com som: {dev}"), DIM),
        _ => (format!("Rekordbox fechado e nada tocando; usando a saída padrão: {dev}"), DIM),
    };
    ui.label(RichText::new(txt).small().color(col));
}

fn status_bar(ui: &mut egui::Ui, u: &UiCtx) {
    let chip = |ui: &mut egui::Ui, on: bool, col: Color32, txt: String| {
        let (bg, fg) = if on { (col, Color32::BLACK) } else { (Color32::from_white_alpha(18), DIM) };
        egui::Frame::NONE.fill(bg).corner_radius(10.0).inner_margin(egui::Margin::symmetric(8, 2)).show(ui, |ui| {
            ui.label(RichText::new(txt).small().strong().color(fg));
        });
    };
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        if u.rec.active {
            let s = u.rec.elapsed as u64;
            chip(ui, true, Color32::from_rgb(0xff, 0x33, 0x44), format!("REC {:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60));
        }
        let kick = u.sig.beat > 0.5;
        chip(ui, kick, CB, "KICK".into());
        let bpm = if u.sig.bpm > 0.0 { format!("{:.1} BPM", u.sig.bpm) } else { "— BPM".into() };
        if u.li.active() {
            chip(ui, true, CH, format!("LINK {bpm}"));
        } else {
            chip(ui, false, CH, format!("áudio {bpm}"));
        }
        chip(ui, u.midi_status.starts_with("DDJ-FLX4 reconhecida"), CM, "FLX4".into());
        if let Some(a) = u.status.auto.as_ref().filter(|a| a.rekordbox_running) {
            // aceso = o som do Pulso está vindo da saída do Rekordbox
            let on = a.rekordbox_out.is_some() && a.rekordbox_out == a.device;
            chip(ui, on, CM, "REKORDBOX".into());
        }
        chip(ui, u.out_monitor.is_some(), CH, if u.out_monitor.is_some() { "PROJETOR".into() } else { "janela".into() });
        if u.sig.tension > 0.15 {
            chip(ui, true, CB, format!("BUILD-UP {:.0}%", u.sig.tension * 100.0));
        }
        if let Some(t) = u.pending {
            chip(ui, true, CM, format!("esperando o kick: {}", t.def().name));
        }
        chip(ui, true, Color32::from_rgb(0xe6, 0xe0, 0xf0), u.p.theme_id().def().name.to_string());
        if u.blackout {
            chip(ui, true, Color32::from_rgb(0xe6, 0xe0, 0xf0), "BLACKOUT".into());
        }
        if u.hold {
            chip(ui, true, CH, "TRAVADO".into());
        }
        if u.p.safety.safe_mode {
            chip(ui, true, Color32::from_rgb(0x6c, 0xf0, 0x9a), "SAFE MODE".into());
        }
    });
}

fn panel(ui: &mut egui::Ui, u: &mut UiCtx) {
    let cur = u.p.theme_id();
    ui.add_space(6.0);
    logo(ui);
    ui.add_space(4.0);
    rec_section(ui, u);
    live_controls(ui, u);
    ui.add_space(6.0);
    tab_bar(ui);
    fx_section(ui, u);
    cams_section(ui, u);
    set_section(ui, u);

    // ---------- tema ----------
    section(ui, "Tema", true, |ui| {
        let cur = u.p.theme_id();
        egui::Grid::new("temas").num_columns(2).spacing([6.0, 6.0]).show(ui, |ui| {
            for (i, t) in ORDER.iter().enumerate() {
                let d = t.def();
                let wait = if u.pending == Some(*t) { "  (no kick…)" } else { "" };
                let txt = format!("{} · {}{wait}", i + 1, d.name);
                let mut job = RichText::new(txt).strong();
                if *t == cur {
                    job = job.color(Color32::WHITE);
                }
                let b = egui::Button::new(job).min_size(egui::vec2(170.0, 40.0)).selected(*t == cur);
                let r = ui.add(b).on_hover_text(d.genres);
                if r.clicked() {
                    u.actions.push(Action::SetTheme(*t));
                }
                if i % 2 == 1 {
                    ui.end_row();
                }
            }
        });
        ui.label(RichText::new(cur.def().desc).small());
        if ui.button("Restaurar padrão do tema").clicked() {
            u.actions.push(Action::ResetTheme);
        }
        ui.add_space(4.0);
        presets_ui(ui, u);
    });

    // ---------- transições ----------
    section(ui, "Transições", true, |ui| {
        ui.horizontal(|ui| {
            if ui.button("PHRASE SYNC").on_hover_text("Aperte no tempo 1 da frase (ou tecla G): a troca automática passa a cair nas viradas de frase da música.").clicked() {
                u.actions.push(Action::PhraseSync);
            }
            ui.label(RichText::new("tecla G · a troca automática não repete os últimos temas").small().color(DIM));
        });
        let mode_txt = match u.p.tr_mode.parse::<usize>() {
            Ok(i) if i < TRN.len() => TRN[i].0.to_string(),
            _ => "Automática (combina com os temas)".to_string(),
        };
        egui::ComboBox::from_id_salt("trMode").width(350.0).selected_text(mode_txt).show_ui(ui, |ui| {
            if ui.selectable_label(u.p.tr_mode == "auto", "Automática (combina com os temas)").clicked() {
                u.p.tr_mode = "auto".into();
                u.changed = true;
            }
            for (i, (n, d)) in TRN.iter().enumerate() {
                let k = i.to_string();
                if ui.selectable_label(u.p.tr_mode == k, *n).on_hover_text(*d).clicked() {
                    u.p.tr_mode = k;
                    u.changed = true;
                }
            }
        });
        ui.horizontal(|ui| {
            let durs = [(1, "1 batida"), (2, "2 batidas"), (4, "4 batidas"), (8, "8 batidas"), (0, "Corte seco")];
            let cur_d = durs.iter().find(|d| d.0 == u.p.tr_dur).map(|d| d.1).unwrap_or("2 batidas");
            egui::ComboBox::from_id_salt("trDur").width(160.0).selected_text(cur_d).show_ui(ui, |ui| {
                for (v, n) in durs {
                    if ui.selectable_label(u.p.tr_dur == v, n).clicked() {
                        u.p.tr_dur = v;
                        u.changed = true;
                    }
                }
            });
            let autos = [(0, "Tema fixo"), (16, "Novo tema a cada 16"), (32, "Novo tema a cada 32"), (64, "Novo tema a cada 64")];
            let cur_a = autos.iter().find(|d| d.0 == u.p.tr_auto).map(|d| d.1).unwrap_or("Tema fixo");
            egui::ComboBox::from_id_salt("trAuto").width(180.0).selected_text(cur_a).show_ui(ui, |ui| {
                for (v, n) in autos {
                    if ui.selectable_label(u.p.tr_auto == v, n).clicked() {
                        u.p.tr_auto = v;
                        u.actions.push(Action::TrAutoChanged);
                    }
                }
            });
        });
        if ui.checkbox(&mut u.p.tr_kick, "Começar a transição no próximo kick").changed() {
            u.changed = true;
        }
        ui.label(RichText::new(&u.tr_info).small().color(DIM));
    });

    profiles_section(ui, u);
    look_section(ui, u);
    mapping_section(ui, u);
    style_section(ui, u);
    blocks_section(ui, u);
    overlay_section(ui, u);

    // ---------- áudio ----------
    section(ui, "Fonte de áudio", true, |ui| {
        let is_demo = u.p.audio.kind == "demo";
        let is_auto = !is_demo && u.p.audio.kind != "loopback" && u.p.audio.kind != "input";
        ui.horizontal(|ui| {
            if ui.selectable_label(is_auto, RichText::new("Automático").strong()).on_hover_text(
                "Acha sozinho a saída onde o Rekordbox está tocando (PC MASTER OUT). Sem o Rekordbox, usa a saída que tem som.",
            ).clicked() {
                u.actions.push(Action::SetSource(Source::Auto));
            }
            if ui.selectable_label(is_demo, "Demonstração").clicked() {
                u.actions.push(Action::SetSource(Source::Demo));
            }
            if ui.button("Atualizar lista").clicked() {
                u.actions.push(Action::RefreshDevices);
            }
        });
        if is_auto {
            auto_line(ui, u.status.auto.as_ref());
        }
        let sel_text = if is_demo || is_auto { "escolher manualmente…".to_string() } else { u.p.audio.device.clone() };
        egui::ComboBox::from_id_salt("dev").width(350.0).selected_text(sel_text).show_ui(ui, |ui| {
            ui.label(RichText::new("Saídas (captura do que toca nelas)").color(DIM).small());
            for d in u.devices.iter().filter(|d| d.kind == DeviceKind::Loopback) {
                let on = !is_demo && u.p.audio.kind == "loopback" && u.p.audio.device == d.name;
                let t = format!("{}{}", d.name, if d.is_default { "  (padrão)" } else { "" });
                if ui.selectable_label(on, t).clicked() {
                    u.actions.push(Action::SetSource(Source::Device { kind: DeviceKind::Loopback, name: d.name.clone() }));
                }
            }
            ui.separator();
            ui.label(RichText::new("Entradas (mic, VB-Cable…)").color(DIM).small());
            for d in u.devices.iter().filter(|d| d.kind == DeviceKind::Input) {
                let on = !is_demo && u.p.audio.kind == "input" && u.p.audio.device == d.name;
                let t = format!("{}{}", d.name, if d.is_default { "  (padrão)" } else { "" });
                if ui.selectable_label(on, t).clicked() {
                    u.actions.push(Action::SetSource(Source::Device { kind: DeviceKind::Input, name: d.name.clone() }));
                }
            }
        });
        let st = u.status;
        let lv = (u.sig.raw * 100.0).round() as i32;
        let mut line = format!("Fonte: {}", if st.label.is_empty() { "—" } else { &st.label });
        if !is_demo {
            line += &format!(" · sinal {lv}%");
            if st.silent_for > 1.0 {
                line += " (nada chegando: a saída está parada?)";
            }
            if st.sample_rate > 0 {
                line += &format!(" · {} Hz", st.sample_rate);
            }
        }
        if u.sig.bpm > 0.0 && (is_demo || lv > 0) {
            line += &format!(" · ~{} BPM", u.sig.bpm.round());
        }
        ui.label(RichText::new(line).small().color(DIM));
        if let Some(e) = &st.error {
            ui.label(RichText::new(e).small().color(Color32::from_rgb(0xff, 0x5a, 0x8a)));
        }
    });

    // ---------- cores e níveis ----------
    section(ui, "Cores e níveis", true, |ui| {
        let mut ch = false;
        let (sig_b, sig_m, sig_h, sig_s) = (u.sig.bass, u.sig.mid, u.sig.high, u.sig.sn);
        for (hex, name, v) in [(&mut u.p.cur.c_b, "Grave", sig_b), (&mut u.p.cur.c_m, "Médio", sig_m), (&mut u.p.cur.c_h, "Agudo", sig_h)] {
            ui.horizontal(|ui| {
                let c = color_edit(ui, hex, &mut ch);
                // cor preta some no medidor: usa um cinza
                let mc = if c.r() as u16 + c.g() as u16 + c.b() as u16 > 60 { c } else { Color32::GRAY };
                meter(ui, name, v, mc);
            });
        }
        ui.horizontal(|ui| {
            ui.add_space(30.0);
            meter(ui, "Caixa", sig_s, Color32::from_rgb(0xf1, 0xec, 0xf7));
        });
        u.changed |= ch;
    });

    // ---------- efeitos ----------
    section(ui, "Efeitos", true, |ui| {
        let extra = cur.def().extra;
        for (k, label, band, min, max, step) in FX {
            let Some(v) = u.p.cur.get_mut(k) else { continue };
            let name = if k == "solar" { format!("Extra: {extra}") } else { label.to_string() };
            ui.horizontal(|ui| {
                ui.label(&name);
                if !band.is_empty() {
                    ui.label(RichText::new(band).small().color(band_color(band)));
                }
            });
            let s = egui::Slider::new(v, min..=max).step_by(step as f64);
            let s = if step >= 1.0 { s.custom_formatter(|v, _| if v < 2.0 { "off".into() } else { format!("{v:.0}") }) } else { s.custom_formatter(|v, _| format!("{:.0}%", v * 100.0)) };
            if ui.add(s).changed() {
                u.changed = true;
            }
        }
    });

    // ---------- sensibilidade ----------
    section(ui, "Sensibilidade", false, |ui| {
        for (v, name, band) in [(&mut u.p.s_b, "Grave", "grave"), (&mut u.p.s_m, "Médio", "médio"), (&mut u.p.s_h, "Agudo", "agudo")] {
            ui.horizontal(|ui| {
                ui.label(RichText::new(name).color(band_color(band)));
                if ui.add(egui::Slider::new(v, 0.2..=3.0).custom_formatter(|v, _| format!("{:.0}%", v * 100.0))).changed() {
                    u.changed = true;
                }
            });
        }
    });

    // ---------- saída ----------
    update_section(ui, u);
    section(ui, "Saída (projetor / TV no HDMI)", true, |ui| {
        let sel = if u.p.output.monitor.is_empty() { "automático (a outra tela)".to_string() } else { label_of(u.monitors, &u.p.output.monitor) };
        egui::ComboBox::from_id_salt("mon").width(350.0).selected_text(sel).show_ui(ui, |ui| {
            if ui.selectable_label(u.p.output.monitor.is_empty(), "automático (a outra tela)").clicked() {
                u.actions.push(Action::SetMonitor(String::new()));
            }
            for m in u.monitors {
                if ui.selectable_label(u.p.output.monitor == m.name, &m.label).clicked() {
                    u.actions.push(Action::SetMonitor(m.name.clone()));
                }
            }
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new("sem projetor:").small().color(DIM));
            for (m, n, tip) in [
                ("flutuante", "miniatura por cima", "Janelinha sem borda sempre por cima (ex.: num canto do Rekordbox). Arraste clicando nela."),
                ("janela", "janela", "Janela comum."),
                ("escondida", "escondida", "Sem segunda janela: só o preview do painel. O visual e a gravação continuam em segundo plano."),
            ] {
                if ui.selectable_label(u.p.output.window_mode == m, n).on_hover_text(tip).clicked() {
                    u.actions.push(Action::OutputMode(m.into()));
                }
            }
        });
        ui.horizontal(|ui| {
            let txt = if u.p.output.fullscreen { "Sair da tela cheia (F)" } else { "Tela cheia no projetor (F)" };
            if ui.button(txt).clicked() {
                u.actions.push(Action::ToggleFullscreen);
            }
            let q = [(0.5, "leve"), (0.75, "média"), (1.0, "alta"), (1.5, "máxima")];
            let cur_q = q.iter().find(|x| (x.0 - u.p.q).abs() < 0.01).map(|x| x.1).unwrap_or("alta");
            egui::ComboBox::from_id_salt("q").selected_text(format!("Qualidade {cur_q}")).show_ui(ui, |ui| {
                for (v, n) in q {
                    if ui.selectable_label((v - u.p.q).abs() < 0.01, n).clicked() {
                        u.p.q = v;
                        u.actions.push(Action::QualityChanged);
                    }
                }
            });
            let fps_txt = |v: u32| if v == 0 { "fps da tela".to_string() } else { format!("até {v} fps") };
            egui::ComboBox::from_id_salt("maxfps").selected_text(fps_txt(u.p.output.max_fps)).show_ui(ui, |ui| {
                for v in [0u32, 60, 30] {
                    if ui.selectable_label(u.p.output.max_fps == v, fps_txt(v)).clicked() {
                        u.p.output.max_fps = v;
                        u.changed = true;
                    }
                }
            });
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new("desempenho:").small().color(DIM));
            for pp in pulso_core::params::PERF.iter() {
                if ui.selectable_label(u.p.perf == pp.key, pp.name).on_hover_text(pp.desc).clicked() {
                    u.p.apply_perf(pp.key);
                    u.actions.push(Action::QualityChanged);
                    u.actions.push(Action::CamsReopen);
                }
            }
            if !u.p.perf_bench.is_empty() {
                ui.label(RichText::new("ⓘ").small().color(DIM)).on_hover_text(format!("Medido na primeira abertura: {}", u.p.perf_bench));
            }
            u.changed |= ui.checkbox(&mut u.p.dyn_res, "resolução automática").on_hover_text("Se a placa de vídeo não dá conta, a resolução interna do visual desce sozinha (até 50%) e volta quando sobra folga. O arquivo gravado não muda de tamanho.").changed();
        });
        let saida = match u.out_monitor {
            Some(m) => format!(
                "Saída em tela cheia em {} · renderizando {}×{} ({:.0} fps)",
                u.monitors.iter().find(|x| x.name.trim_start_matches(r"\\.\") == m).map(|x| x.label.as_str()).unwrap_or(m),
                u.stats.render_w,
                u.stats.render_h,
                u.stats.fps
            ),
            None => format!("Saída em janela · renderizando {}×{}", u.stats.render_w, u.stats.render_h),
        };
        ui.label(RichText::new(saida).small().color(if u.out_monitor.is_some() { CH } else { DIM }));
        if ui.checkbox(&mut u.p.output.keep_awake, "Não deixar o Windows apagar a tela durante o set").changed() {
            u.actions.push(Action::KeepAwake);
        }
        ui.label(RichText::new("Use o Windows em modo Estender (Win+P). O visual fica limpo no projetor e o painel só no notebook. Se o cabo cair, a saída volta para uma janela e retorna sozinha.").small().color(DIM));
    });

    // ---------- Ableton Link ----------
    section(ui, "Sincronia (Ableton Link)", true, |ui| {
        if !u.link_built {
            ui.label(RichText::new("Este executável foi compilado sem o Link (falta CMake/LLVM). Usando o BPM do áudio.").small().color(DIM));
        } else {
            if ui.checkbox(&mut u.p.link.enabled, "Seguir o BPM e a batida do Link (Rekordbox)").changed() {
                u.changed = true;
            }
            let li = u.li;
            let txt = if !li.enabled {
                "Link desligado: BPM e batidas vêm do áudio.".to_string()
            } else if li.active() {
                let bar = (li.beat.floor() as i64).div_euclid(4) + 1;
                let beat_in_bar = (li.beat.floor() as i64).rem_euclid(4) + 1;
                format!(
                    "{} {} · {:.1} BPM · compasso {bar} tempo {beat_in_bar}{}",
                    li.peers,
                    if li.peers == 1 { "app na sessão" } else { "apps na sessão" },
                    li.bpm,
                    if li.playing { "" } else { " (parado)" }
                )
            } else {
                "Ninguém na sessão: usando o BPM do áudio. No Rekordbox (Performance), ligue o botão LINK.".to_string()
            };
            ui.label(RichText::new(txt).small().color(if li.active() { CH } else { DIM }));
            if li.active() {
                // quatro tempos do compasso acendendo
                ui.horizontal(|ui| {
                    let cur = (li.beat.floor() as i64).rem_euclid(4);
                    for i in 0..4 {
                        let on = i == cur;
                        let (r, _) = ui.allocate_exact_size(egui::vec2(28.0, 10.0), egui::Sense::hover());
                        ui.painter().rect_filled(r, 3.0, if on { if i == 0 { CB } else { CH } } else { Color32::from_white_alpha(25) });
                    }
                });
            }
            ui.horizontal(|ui| {
                ui.label("Compensação de latência");
                if ui.add(egui::Slider::new(&mut u.p.link.latency_ms, 0.0..=120.0).suffix(" ms")).on_hover_text("Adianta a batida do Link pelo tempo entre renderizar e a imagem sair no projetor.").changed() {
                    u.changed = true;
                }
            });
        }
    });

    // ---------- drop ----------
    section(ui, "Build-up e drop (detectados no áudio)", false, |ui| {
        if ui.checkbox(&mut u.p.drop_fx.enabled, "Tensão no build-up e explosão no drop").changed() {
            u.changed = true;
        }
        ui.horizontal(|ui| {
            ui.label("Força");
            if ui.add(egui::Slider::new(&mut u.p.drop_fx.strength, 0.0..=1.5).custom_formatter(|v, _| format!("{:.0}%", v * 100.0))).changed() {
                u.changed = true;
            }
        });
        if ui.checkbox(&mut u.p.drop_fx.theme_on_drop, "No drop, trocar de tema (queima de flash)").changed() {
            u.changed = true;
        }
        meter(ui, "Tensão", u.sig.tension, CB);
        ui.label(RichText::new(format!("Drops detectados nesta sessão: {}", u.sig.drops)).small().color(DIM));
    });

    // ---------- FLX4 ----------
    section(ui, "DDJ-FLX4", true, |ui| {
        ui.horizontal(|ui| {
            if ui.button("Procurar de novo").clicked() {
                u.actions.push(Action::MidiRescan);
            }
            if ui.button("Ver mapa da FLX4").clicked() {
                *u.show_map = !*u.show_map;
            }
        });
        ui.label(RichText::new(u.midi_status).small().color(DIM));
        if let Some(e) = u.midi_error {
            ui.label(RichText::new(e).small().color(Color32::from_rgb(0xff, 0x5a, 0x8a)));
        }
        let mon = u.ctl.monitor_text();
        if !mon.is_empty() {
            ui.label(RichText::new(mon).small().monospace());
        }
        if ui.checkbox(&mut u.p.xf_themes, "Crossfader mistura dois temas").changed() {
            u.actions.push(Action::XfChanged);
        }
        ui.horizontal(|ui| {
            for (key, side, salt) in [(&mut u.p.xf_a, "Esquerda", "xfA"), (&mut u.p.xf_b, "Direita", "xfB")] {
                let name = ThemeId::from_key(key).map(|t| t.def().name).unwrap_or("?");
                egui::ComboBox::from_id_salt(salt).width(160.0).selected_text(format!("{side}: {name}")).show_ui(ui, |ui| {
                    for t in ORDER {
                        if ui.selectable_label(key == t.key(), t.def().name).clicked() {
                            *key = t.key().to_string();
                            u.actions.push(Action::XfChanged);
                        }
                    }
                });
            }
        });
        ui.horizontal(|ui| {
            if ui.button("Exportar mapeamento").clicked() {
                u.actions.push(Action::MidiExport);
            }
            if ui.button("Importar").clicked() {
                u.actions.push(Action::MidiImport);
            }
        });
        ui.label(RichText::new("O mapeamento fica salvo na config. O arquivo pulso-ddj-flx4.json é o mesmo da versão web.").small().color(DIM));
    });

    // ---------- mídia ----------
    section(ui, "Mídias", true, |ui| {
        if !u.ffmpeg_ok {
            ui.label(RichText::new("ffmpeg não encontrado: vídeo e webcam ficam desligados (winget install Gyan.FFmpeg).").small().color(Color32::from_rgb(0xff, 0xd6, 0xa0)));
        }
        ui.horizontal(|ui| {
            if ui.button("Adicionar imagens, GIFs e vídeos…").clicked() {
                u.actions.push(Action::OpenMedia);
            }
        });
        ui.horizontal(|ui| {
            let cam = u.p.camera.clone().unwrap_or_else(|| "webcam padrão".into());
            egui::ComboBox::from_id_salt("cam").width(220.0).selected_text(cam).show_ui(ui, |ui| {
                if u.cameras.is_empty() {
                    ui.label(RichText::new("Clique em Procurar câmeras").small().color(DIM));
                }
                for c in u.cameras {
                    if ui.selectable_label(u.p.camera.as_deref() == Some(c.as_str()), c).clicked() {
                        u.actions.push(Action::Webcam(Some(c.clone())));
                    }
                }
            });
            if ui.button("Webcam (W)").clicked() {
                u.actions.push(Action::Webcam(None));
            }
            if ui.small_button("Procurar câmeras").clicked() {
                u.actions.push(Action::RefreshCameras);
            }
        });
        if ui.checkbox(&mut u.p.mirror, "Espelhar webcam").changed() {
            u.changed = true;
        }
        if u.media.is_empty() {
            ui.label(RichText::new("Sem mídia: fundo procedural do tema. Também dá para arrastar arquivos para as janelas.").small().color(DIM));
        } else {
            egui::Grid::new("midias").num_columns(3).spacing([6.0, 6.0]).show(ui, |ui| {
                for (i, m) in u.media.iter().enumerate() {
                    let size = egui::vec2(112.0, 70.0);
                    ui.vertical(|ui| {
                        let r = match m.tex {
                            Some(t) => ui.add(egui::Image::new((t, size)).sense(egui::Sense::click()).corner_radius(6.0)),
                            None => ui.add_sized(size, egui::Button::new(m.kind)),
                        };
                        if m.current {
                            ui.painter().rect_stroke(r.rect, 6.0, egui::Stroke::new(2.0_f32, Color32::WHITE), egui::StrokeKind::Outside);
                        }
                        if r.on_hover_text(&m.name).clicked() {
                            u.actions.push(Action::MediaSelect(i));
                        }
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(m.kind).small().color(DIM));
                            if ui.small_button("×").on_hover_text(format!("Remover {}", m.name)).clicked() {
                                u.actions.push(Action::MediaRemove(i));
                            }
                        });
                    });
                    if i % 3 == 2 {
                        ui.end_row();
                    }
                }
            });
            ui.horizontal(|ui| {
                if ui.button("◀ Anterior").clicked() {
                    u.actions.push(Action::MediaStep(-1));
                }
                if ui.button("Próxima ▶").clicked() {
                    u.actions.push(Action::MediaStep(1));
                }
            });
        }
        if let Some(e) = u.media_error {
            ui.label(RichText::new(e).small().color(Color32::from_rgb(0xff, 0x5a, 0x8a)));
        }
        let autos = [(0, "Troca automática desligada"), (4, "Trocar a cada 4 batidas"), (8, "Trocar a cada 8 batidas"), (16, "Trocar a cada 16 batidas"), (32, "Trocar a cada 32 batidas")];
        let cur_a = autos.iter().find(|a| a.0 == u.p.auto).map(|a| a.1).unwrap_or(autos[0].1);
        egui::ComboBox::from_id_salt("mediaAuto").width(250.0).selected_text(cur_a).show_ui(ui, |ui| {
            for (v, n) in autos {
                if ui.selectable_label(u.p.auto == v, n).clicked() {
                    u.p.auto = v;
                    u.changed = true;
                }
            }
        });
        if ui.checkbox(&mut u.p.speed, "Velocidade do GIF/vídeo acompanha o grave").changed() {
            u.changed = true;
        }
    });

    ui.separator();
    ui.label(RichText::new("Atalhos: H painel · F tela cheia · ← → mídia · 1–5 temas (Shift = corte seco) · K caleidoscópio · W webcam · B blackout · P pânico · T travar").small().color(DIM));
    ui.label(RichText::new("Flash e strobo podem incomodar pessoas fotossensíveis; o flash tem limite e o strobo fica em no máximo 8 Hz.").small().color(DIM));
    ui.add_space(12.0);
}

/// Modal "Ver mapa da FLX4": diagrama esquemático; cada controle acende ao receber sinal.
fn flx_window(ctx: &egui::Context, u: &mut UiCtx) {
    let mut open = true;
    egui::Window::new("Mapa da DDJ-FLX4").open(&mut open).default_width(1000.0).resizable(true).collapsible(false).show(ctx, |ui| {
        ui.label(
            RichText::new("Clique num controle para ver o que ele faz no visual. Mexa na controladora e o controle acende aqui. Contorno azul: já mapeado. Amarelo: clique em Aprender e aperte o botão na FLX4.")
                .small()
                .color(DIM),
        );
        let w = ui.available_width().max(400.0);
        let s = w / 1000.0;
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 520.0 * s), egui::Sense::click());
        let o = rect.min;
        let pt = |x: f32, y: f32| egui::pos2(o.x + x * s, o.y + y * s);
        let painter = ui.painter_at(rect);
        painter.rect(
            egui::Rect::from_min_max(pt(10.0, 10.0), pt(990.0, 510.0)),
            26.0 * s,
            Color32::from_rgb(0x14, 0x10, 0x1b),
            egui::Stroke::new(2.0_f32, Color32::from_rgb(0x2c, 0x25, 0x36)),
            egui::StrokeKind::Inside,
        );
        let small = egui::FontId::proportional((10.5 * s).max(8.0));
        for (t, x, y) in [("DECK 1", 205.0, 60.0), ("DECK 2", 795.0, 60.0), ("MIXER", 500.0, 62.0), ("BEAT FX", 560.0, 36.0)] {
            painter.text(pt(x, y), egui::Align2::CENTER_CENTER, t, small.clone(), Color32::from_rgb(0x8f, 0x86, 0xa0));
        }
        let ctl = &*u.ctl;
        let cyan = Color32::from_rgb(0x22, 0xe6, 0xff);
        let mut hit_idx = None;
        let click = resp.clicked().then(|| resp.interact_pointer_pos()).flatten();
        for (i, c) in ctl.preset.ctls.iter().enumerate() {
            let fill = if ctl.is_lit(i) { cyan } else { Color32::from_rgb(0x1f, 0x1a, 0x28) };
            let learning = ctl.learning == Some(i);
            let stroke = if *u.sel_ctl == Some(i) {
                egui::Stroke::new(3.0_f32, Color32::WHITE)
            } else if learning || !ctl.preset.has_map(i) {
                egui::Stroke::new(1.5_f32, Color32::from_rgb(0xff, 0xd6, 0xa0))
            } else {
                egui::Stroke::new(1.5_f32, cyan)
            };
            let text_col = if ctl.is_lit(i) { Color32::BLACK } else { Color32::from_rgb(0xd9, 0xd1, 0xe6) };
            match c.shape {
                Shape::Rect { x, y, w: rw, h: rh } => {
                    let r = egui::Rect::from_min_max(pt(x, y), pt(x + rw, y + rh));
                    painter.rect(r, (rh / 3.0).min(8.0) * s, fill, stroke, egui::StrokeKind::Inside);
                    if rh > rw {
                        // texto vertical (TEMPO, fader do canal)
                        let g = painter.layout_no_wrap(c.label.clone(), small.clone(), text_col);
                        let sz = g.size();
                        let pos = r.center() + egui::vec2(-sz.y / 2.0, sz.x / 2.0);
                        painter.add(egui::epaint::TextShape::new(pos, g, text_col).with_angle(-std::f32::consts::FRAC_PI_2));
                    } else {
                        painter.text(r.center(), egui::Align2::CENTER_CENTER, &c.label, small.clone(), text_col);
                    }
                    if click.is_some_and(|p| r.contains(p)) {
                        hit_idx = Some(i);
                    }
                }
                Shape::Circle { x, y, r } => {
                    painter.circle(pt(x, y), r * s, fill, stroke);
                    let ty = if r < 22.0 { y + r + 8.0 } else { y };
                    let tc = if r < 22.0 { Color32::from_rgb(0xd9, 0xd1, 0xe6) } else { text_col };
                    painter.text(pt(x, ty), egui::Align2::CENTER_CENTER, &c.label, small.clone(), tc);
                    if click.is_some_and(|p| p.distance(pt(x, y)) <= r * s) {
                        hit_idx = Some(i);
                    }
                }
            }
        }
        if let Some(i) = hit_idx {
            *u.sel_ctl = Some(i);
        }
        let sel = u.sel_ctl.or_else(|| ctl.preset.index("jog0"));
        let Some(i) = sel else { return };
        let c = &u.ctl.preset.ctls[i];
        egui::Frame::NONE.fill(Color32::from_white_alpha(12)).corner_radius(12.0).inner_margin(12.0).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(&c.name).strong().size(15.0));
            ui.label(&c.fx);
            let learned = u.ctl.preset.learned.get(&c.id).copied();
            let code = if c.base == "pad" {
                format!("Pads: notas 0x97 (deck 1) / 0x99 (deck 2), SHIFT 0x98 / 0x9A. O modo vem da faixa da nota: {}.", PADMODES.join(", "))
            } else if !c.msgs.is_empty() {
                let l: Vec<String> = c.msgs.iter().map(|(st, d1, v)| format!("{}{}", fmt_key((*st, *d1)), if v.is_empty() { String::new() } else { format!(" {v}") })).collect();
                format!("MIDI: {}", l.join(" · "))
            } else if let Some(k) = learned {
                format!("MIDI aprendido: {}", fmt_key(k))
            } else {
                "A mensagem deste botão não é documentada; clique em Aprender e depois aperte o botão na FLX4.".into()
            };
            ui.label(RichText::new(code).small().monospace().color(DIM));
            if c.learnable() {
                ui.horizontal(|ui| {
                    let learning = u.ctl.learning == Some(i);
                    let txt = if learning { "Aperte o botão na FLX4…" } else if learned.is_some() { "Aprender de novo" } else { "Aprender" };
                    if ui.button(txt).clicked() {
                        u.ctl.learning = if learning { None } else { Some(i) };
                    }
                    if learned.is_some() && ui.button("Esquecer").clicked() {
                        u.actions.push(Action::Forget(i));
                    }
                });
            }
        });
    });
    if !open {
        *u.show_map = false;
        u.ctl.learning = None;
    }
}

#[cfg(test)]
mod tests {
    /// Símbolos usados no painel e no mapa da FLX4 precisam existir nas fontes do egui
    /// (senão aparecem como um quadradinho, como aconteceu com ● e ■).
    #[test]
    fn simbolos_do_painel_existem_na_fonte() {
        let ctx = egui::Context::default();
        let _ = ctx.run(Default::default(), |_| {});
        let font = egui::FontId::proportional(14.0);
        let mut faltando = vec![];
        for c in ['×', '◀', '▶', '✔', '·', '–', 'é', 'ç', 'ã'] {
            if !ctx.fonts_mut(|f| f.has_glyphs(&font, &c.to_string())) {
                faltando.push(c);
            }
        }
        assert!(faltando.is_empty(), "sem glifo: {faltando:?}");
    }
}

fn label_of(ms: &[MonInfo], name: &str) -> String {
    ms.iter().find(|m| m.name == name).map(|m| m.label.clone()).unwrap_or_else(|| format!("{name} (desconectado)"))
}
