//! # MyWebCam
//!
//! Aplicativo desktop nativo e leve para controle direto de parâmetros de hardware
//! de webcams no Windows via DirectShow (`IAMVideoProcAmp` e `IAMCameraControl`),
//! sem bloquear o stream de vídeo para OBS Studio, navegador ou apps de reunião.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(target_os = "linux")]
mod cli;
#[cfg(not(target_os = "linux"))]
mod directshow;
mod icons;
mod models;
mod settings;
mod theme;
#[cfg(target_os = "linux")]
mod v4l2;

use eframe::egui;
use std::path::PathBuf;
use std::sync::Arc;

#[cfg(not(target_os = "linux"))]
use crate::directshow::DirectShowSession;
// No Linux a sessão V4L2 expõe exatamente a mesma superfície pública usada pela interface
// (`devices`, `bind_device`, `read_all_properties`, `apply_property`), por isso o alias.
use crate::icons::{
    icon_button_refresh, icon_button_reset, icon_button_theme, modern_toggle_switch,
    paint_brand_icon,
};
use crate::models::{CameraProperty, ControlCategory, ControlWidgetKind, FLAG_AUTO, FLAG_MANUAL};
#[cfg(not(target_os = "linux"))]
use crate::models::{cam_ctrl_metadata, proc_amp_metadata};
use crate::settings::{
    SavedPropValue, SavedSettingsFile, load_settings, resolve_settings_path, save_settings,
};
use crate::theme::{ThemePalette, apply_theme_visuals};
#[cfg(target_os = "linux")]
use crate::v4l2::V4l2Session as DirectShowSession;

/// Bytes RGBA 64x64 do ícone oficial da aplicação embutidos em tempo de compilação.
const APP_ICON_RGBA: &[u8] = include_bytes!("../assets/icon_64.rgba");

/// Localiza o índice da câmera cujo perfil salvo deve ser restaurado.
///
/// O perfil é gravado com `profile_key` (Linux: `linux:<by-id>`; Windows: nome amigável), então
/// a comparação usa a mesma chave. O nome amigável continua aceito como formato legado — arquivos
/// gravados por versões anteriores (e os do Windows) guardavam apenas o nome.
fn find_saved_camera_index(
    last_saved: Option<&str>,
    devices: &[crate::models::CameraDeviceInfo],
    profile_key_of: impl Fn(usize) -> String,
) -> Option<usize> {
    let wanted = last_saved?.trim();
    if wanted.is_empty() {
        return None;
    }
    devices
        .iter()
        .enumerate()
        .find(|(idx, dev)| profile_key_of(*idx) == wanted || dev.friendly_name == wanted)
        .map(|(idx, _)| idx)
}

/// Constrói o `egui::IconData` da janela a partir dos bytes RGBA embutidos.
fn load_window_icon() -> Arc<egui::IconData> {
    Arc::new(egui::IconData {
        rgba: APP_ICON_RGBA.to_vec(),
        width: 64,
        height: 64,
    })
}

/// Estado principal da interface do aplicativo MyWebCam.
pub struct MyWebCamApp {
    session: DirectShowSession,
    selected_device_idx: usize,
    properties: Vec<CameraProperty>,
    show_unsupported: bool,
    dark_mode: bool,
    status_message: String,
    status_is_error: bool,
    saved_settings: SavedSettingsFile,
    settings_path: PathBuf,
}

impl MyWebCamApp {
    /// Inicializa o aplicativo, carrega preferências salvas, detecta câmeras conectadas
    /// e restaura automaticamente o perfil salvo da câmera selecionada (se existir).
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let settings_path = resolve_settings_path();
        let saved_settings = load_settings(&settings_path);

        let dark_mode = saved_settings.dark_mode.unwrap_or(true);
        apply_theme_visuals(&cc.egui_ctx, dark_mode);

        let session = DirectShowSession::new();

        // Prioriza a última câmera utilizada (comparando a mesma chave de perfil que foi salva);
        // caso não esteja conectada, escolhe a primeira com controles suportados.
        let best_idx = find_saved_camera_index(
            saved_settings.last_camera_name.as_deref(),
            &session.devices,
            |idx| session.profile_key(idx),
        )
        .or_else(|| {
            session
                .devices
                .iter()
                .position(|d| d.has_proc_amp || d.has_cam_ctrl)
        })
        .unwrap_or(0);

        let mut app = Self {
            session,
            selected_device_idx: best_idx,
            properties: Vec::new(),
            show_unsupported: false,
            dark_mode,
            status_message: String::new(),
            status_is_error: false,
            saved_settings,
            settings_path,
        };

        if !app.session.devices.is_empty() {
            app.select_device(best_idx);
        } else {
            #[cfg(not(target_os = "linux"))]
            {
                app.properties = Self::demo_properties();
                app.status_message = "Nenhuma câmera detectada (modo demonstração)".to_string();
            }
            #[cfg(target_os = "linux")]
            {
                // Linux: nunca simular hardware. Sem câmera é erro explícito na barra de status
                // e todos os controles aparecem como não suportados ("N/D").
                app.properties = app.session.read_all_properties();
                app.status_message = app.session.no_device_message();
                app.status_is_error = true;
            }
        }

        app
    }

    /// Gera um conjunto de propriedades de demonstração quando nenhuma webcam física está conectada.
    #[cfg(not(target_os = "linux"))]
    fn demo_properties() -> Vec<CameraProperty> {
        let mut props = Vec::new();
        for id in [0, 1, 3, 4, 7, 8, 9, 13] {
            let (pt, tech, desc, (min, max, step, def)) = proc_amp_metadata(id);
            props.push(CameraProperty {
                category: ControlCategory::ProcAmp,
                prop_id: id,
                name_pt: pt.to_string(),
                name_tech: tech.to_string(),
                description: desc.to_string(),
                supported: true,
                min,
                max,
                step,
                default_val: def,
                value: def,
                caps_flags: if id == 7 {
                    FLAG_AUTO | FLAG_MANUAL
                } else {
                    FLAG_MANUAL
                },
                current_flags: if id == 7 { FLAG_AUTO } else { FLAG_MANUAL },
            });
        }
        for id in [3, 6, 4, 0, 1, 19] {
            let (pt, tech, desc, (min, max, step, def)) = cam_ctrl_metadata(id);
            props.push(CameraProperty {
                category: ControlCategory::CameraControl,
                prop_id: id,
                name_pt: pt.to_string(),
                name_tech: tech.to_string(),
                description: desc.to_string(),
                supported: true,
                min,
                max,
                step,
                default_val: def,
                value: def,
                caps_flags: if id == 4 || id == 6 {
                    FLAG_AUTO | FLAG_MANUAL
                } else {
                    FLAG_MANUAL
                },
                current_flags: if id == 4 || id == 6 {
                    FLAG_AUTO
                } else {
                    FLAG_MANUAL
                },
            });
        }
        props
    }

    /// Vincula a câmera pelo índice, lê suas propriedades e aplica o perfil salvo (se houver).
    fn select_device(&mut self, idx: usize) {
        self.selected_device_idx = idx;
        if idx < self.session.devices.len() {
            self.properties = self.session.bind_device(idx);
            // Chave estável de perfil (no Windows é o nome amigável; no Linux, `/dev/v4l/by-id`).
            let dev_name = self.session.profile_key(idx);
            let supported_count = self.session.devices[idx].supported_count;

            #[cfg(target_os = "linux")]
            {
                if let Some(err) = self.session.open_error.clone() {
                    self.status_message = err;
                    self.status_is_error = true;
                    return;
                }
            }

            let applied_from_profile = self.apply_saved_profile(&dev_name);
            if applied_from_profile > 0 {
                self.status_message = format!("Perfil restaurado • {supported_count} controles");
            } else {
                self.status_message = format!("{supported_count} controles ativos");
            }
            self.status_is_error = false;
        } else {
            #[cfg(not(target_os = "linux"))]
            {
                self.properties = Self::demo_properties();
                self.status_message = "Nenhuma câmera detectada (demonstração)".to_string();
                self.status_is_error = false;
            }
            #[cfg(target_os = "linux")]
            {
                self.properties = self.session.read_all_properties();
                self.status_message = self.session.no_device_message();
                self.status_is_error = true;
            }
        }
    }

    /// Reaplica no hardware todas as propriedades salvas anteriormente para a câmera informada.
    fn apply_saved_profile(&mut self, cam_name: &str) -> usize {
        let Some(saved_list) = self.saved_settings.cameras.get(cam_name).cloned() else {
            return 0;
        };

        let mut applied = 0;
        for saved in &saved_list {
            if let Some(prop) = self
                .properties
                .iter_mut()
                .find(|p| p.supported && p.category == saved.category && p.prop_id == saved.prop_id)
            {
                prop.value = saved.value.clamp(prop.min, prop.max);
                if saved.flags != 0 {
                    prop.current_flags = saved.flags;
                }
                if self.session.apply_property(prop).is_ok() {
                    applied += 1;
                }
            }
        }
        applied
    }

    /// Restaura todas as propriedades suportadas da câmera atual para seus padrões de fábrica.
    fn reset_all_to_defaults(&mut self) {
        let mut count = 0;
        let mut errors = 0;
        for prop in &mut self.properties {
            if prop.supported {
                prop.value = prop.default_val;
                if prop.default_is_auto() {
                    prop.current_flags = FLAG_AUTO;
                } else if prop.supports_manual() {
                    prop.current_flags = FLAG_MANUAL;
                }
                match self.session.apply_property(prop) {
                    Ok(()) => count += 1,
                    Err(_) => errors += 1,
                }
            }
        }
        if errors > 0 {
            self.status_message = format!("Padrões restaurados ({count} ok, {errors} falhas)");
            self.status_is_error = true;
        } else {
            self.status_message = format!("Padrões restaurados ({count} controles)");
            self.status_is_error = false;
        }
    }

    /// Salva o perfil atual da câmera selecionada e a preferência de tema em `mywebcam_settings.json`.
    fn save_current_settings(&mut self) {
        let cam_name = self.session.profile_key(self.selected_device_idx);

        let saved_list: Vec<SavedPropValue> = self
            .properties
            .iter()
            .filter(|p| p.supported)
            .map(|p| SavedPropValue {
                category: p.category,
                prop_id: p.prop_id,
                value: p.value,
                flags: p.current_flags,
            })
            .collect();

        self.saved_settings.last_camera_name = Some(cam_name.clone());
        self.saved_settings.dark_mode = Some(self.dark_mode);
        self.saved_settings
            .cameras
            .insert(cam_name.clone(), saved_list);

        match save_settings(&self.settings_path, &self.saved_settings) {
            Ok(()) => {
                self.status_message = "Perfil salvo com sucesso".to_string();
                self.status_is_error = false;
            }
            Err(err) => {
                self.status_message = err;
                self.status_is_error = true;
            }
        }
    }

    /// Alterna o tema visual e persiste imediatamente a escolha do usuário no arquivo de configurações.
    fn set_dark_mode(&mut self, ctx: &egui::Context, is_dark: bool) {
        if self.dark_mode == is_dark {
            return;
        }
        self.dark_mode = is_dark;
        apply_theme_visuals(ctx, is_dark);
        self.saved_settings.dark_mode = Some(is_dark);
        let _ = save_settings(&self.settings_path, &self.saved_settings);
    }

    /// Aplica um preset rápido de temperatura de cor (em Kelvin) no controle de Balanço de Branco.
    fn apply_white_balance_preset(&mut self, kelvin: i32, label: &str) {
        for prop in &mut self.properties {
            if prop.category == ControlCategory::ProcAmp && prop.prop_id == 7 && prop.supported {
                prop.current_flags = FLAG_MANUAL;
                prop.value = kelvin.clamp(prop.min, prop.max);
                match self.session.apply_property(prop) {
                    Ok(()) => {
                        self.status_message = format!("Balanço de Branco: {label}");
                        self.status_is_error = false;
                    }
                    Err(err) => {
                        self.status_message = err;
                        self.status_is_error = true;
                    }
                }
                return;
            }
        }
    }

    /// Ativa o modo automático para o controle de Balanço de Branco.
    fn apply_white_balance_auto(&mut self) {
        for prop in &mut self.properties {
            if prop.category == ControlCategory::ProcAmp && prop.prop_id == 7 && prop.supported {
                prop.current_flags = FLAG_AUTO;
                match self.session.apply_property(prop) {
                    Ok(()) => {
                        self.status_message = "Balanço de Branco: Automático".to_string();
                        self.status_is_error = false;
                    }
                    Err(err) => {
                        self.status_message = err;
                        self.status_is_error = true;
                    }
                }
                return;
            }
        }
    }
}

impl eframe::App for MyWebCamApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let palette = ThemePalette::from_dark_mode(self.dark_mode);

        // CABEÇALHO CORPORATIVO MINIMALISTA
        egui::Panel::top("top_header")
            .frame(
                egui::Frame::NONE
                    .fill(palette.bg_header_footer)
                    .inner_margin(egui::Margin::symmetric(16, 11))
                    .stroke(egui::Stroke::new(1.0, palette.border_subtle)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    // Identidade discreta: ícone vetorial da lente + nome MyWebCam
                    paint_brand_icon(
                        ui,
                        24.0,
                        palette.bg_surface,
                        palette.accent,
                        palette.border_control,
                    );
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new("MyWebCam")
                            .strong()
                            .size(14.5)
                            .color(palette.text_primary),
                    );
                    egui::Frame::NONE
                        .fill(palette.bg_surface)
                        .corner_radius(egui::CornerRadius::same(4))
                        .stroke(egui::Stroke::new(1.0, palette.border_subtle))
                        .inner_margin(egui::Margin::symmetric(5, 1))
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new(concat!("v", env!("CARGO_PKG_VERSION")))
                                    .monospace()
                                    .size(10.0)
                                    .color(palette.text_muted),
                            );
                        });

                    // Controles de dispositivo alinhados à direita
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icon_button_refresh(
                            ui,
                            24.0,
                            palette.bg_surface,
                            palette.bg_hover,
                            palette.border_control,
                            palette.text_secondary,
                        )
                        .on_hover_text("Recarregar câmeras conectadas")
                        .clicked()
                        {
                            self.session.refresh_devices();
                            let idx = self
                                .selected_device_idx
                                .min(self.session.devices.len().saturating_sub(1));
                            self.select_device(idx);
                        }

                        let current_cam_label = self
                            .session
                            .devices
                            .get(self.selected_device_idx)
                            .map(|d| d.friendly_name.clone())
                            .unwrap_or_else(|| "Modo Demonstração".to_string());

                        let mut new_selection = None;
                        egui::ComboBox::from_id_salt("camera_device_selector")
                            .width(230.0)
                            .selected_text(
                                egui::RichText::new(current_cam_label)
                                    .size(12.0)
                                    .color(palette.text_primary),
                            )
                            .show_ui(ui, |ui| {
                                for dev in &self.session.devices {
                                    let label = if dev.supported_count > 0 {
                                        format!(
                                            "{}  ({} controles)",
                                            dev.friendly_name, dev.supported_count
                                        )
                                    } else {
                                        dev.friendly_name.clone()
                                    };
                                    if ui
                                        .selectable_label(
                                            self.selected_device_idx == dev.index,
                                            egui::RichText::new(label).size(12.0),
                                        )
                                        .clicked()
                                    {
                                        new_selection = Some(dev.index);
                                    }
                                }
                            });

                        if let Some(idx) = new_selection {
                            self.select_device(idx);
                        }
                    });
                });
            });

        // RODAPÉ MINIMALISTA
        egui::Panel::bottom("bottom_footer")
            .frame(
                egui::Frame::NONE
                    .fill(palette.bg_header_footer)
                    .inner_margin(egui::Margin::symmetric(16, 9))
                    .stroke(egui::Stroke::new(1.0, palette.border_subtle)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    // Indicador de status vetorial limpo
                    let (dot_rect, _) =
                        ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
                    let dot_color = if self.status_is_error {
                        palette.status_err
                    } else {
                        palette.status_ok
                    };
                    ui.painter()
                        .circle_filled(dot_rect.center(), 3.2, dot_color);

                    ui.label(
                        egui::RichText::new(&self.status_message)
                            .size(11.0)
                            .color(palette.text_secondary),
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        // Alternador compacto de tema com ícones vetoriais Sol / Lua
                        egui::Frame::NONE
                            .fill(palette.bg_surface)
                            .corner_radius(egui::CornerRadius::same(6))
                            .stroke(egui::Stroke::new(1.0, palette.border_subtle))
                            .inner_margin(egui::Margin::same(2))
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.x = 2.0;
                                if icon_button_theme(
                                    ui,
                                    false,
                                    self.dark_mode,
                                    palette.accent,
                                    palette.bg_hover,
                                    palette.on_accent,
                                    palette.text_muted,
                                )
                                .on_hover_text("Tema Escuro (Azul Aço)")
                                .clicked()
                                {
                                    self.set_dark_mode(&ctx, true);
                                }
                                if icon_button_theme(
                                    ui,
                                    true,
                                    !self.dark_mode,
                                    palette.accent,
                                    palette.bg_hover,
                                    palette.on_accent,
                                    palette.text_muted,
                                )
                                .on_hover_text("Tema Claro (Estúdio Monocromático)")
                                .clicked()
                                {
                                    self.set_dark_mode(&ctx, false);
                                }
                            });

                        // Botão primário sólido: Salvar
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new("Salvar")
                                        .strong()
                                        .size(11.5)
                                        .color(palette.on_accent),
                                )
                                .fill(palette.accent)
                                .stroke(egui::Stroke::new(1.0, palette.accent))
                                .corner_radius(egui::CornerRadius::same(6))
                                .min_size(egui::vec2(64.0, 24.0)),
                            )
                            .on_hover_text("Salvar perfil atual da câmera")
                            .clicked()
                        {
                            self.save_current_settings();
                        }

                        // Botão secundário discreto: Padrões
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new("Padrões")
                                        .size(11.5)
                                        .color(palette.text_secondary),
                                )
                                .fill(palette.bg_surface)
                                .stroke(egui::Stroke::new(1.0, palette.border_control))
                                .corner_radius(egui::CornerRadius::same(6))
                                .min_size(egui::vec2(64.0, 24.0)),
                            )
                            .on_hover_text("Restaurar padrões de fábrica da câmera")
                            .clicked()
                        {
                            self.reset_all_to_defaults();
                        }

                        ui.checkbox(
                            &mut self.show_unsupported,
                            egui::RichText::new("Ocultas")
                                .size(11.0)
                                .color(palette.text_muted),
                        )
                        .on_hover_text(
                            "Mostrar também opções DirectShow não suportadas pelo hardware",
                        );
                    });
                });
            });

        // PAINEL CENTRAL EM COLUNA ÚNICA
        egui::CentralPanel::default()
            .frame(
                egui::Frame::NONE
                    .fill(palette.bg_main)
                    .inner_margin(egui::Margin::symmetric(16, 12)),
            )
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("main_single_column_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_max_width(ui.available_width());
                        self.render_image_color_block(ui, &palette);
                        ui.add_space(10.0);
                        self.render_optics_ptz_block(ui, &palette);
                        ui.add_space(4.0);
                    });
            });
    }
}

impl MyWebCamApp {
    /// Renderiza o card "IMAGEM, LUZ E COR" (`IAMVideoProcAmp`) com controle segmentado de Balanço de Branco.
    fn render_image_color_block(&mut self, ui: &mut egui::Ui, palette: &ThemePalette) {
        egui::Frame::NONE
            .fill(palette.bg_card)
            .corner_radius(egui::CornerRadius::same(8))
            .stroke(egui::Stroke::new(1.0, palette.border_subtle))
            .inner_margin(egui::Margin::symmetric(14, 10))
            .show(ui, |ui| {
                // Cabeçalho da seção
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("IMAGEM, LUZ E COR")
                            .strong()
                            .size(11.0)
                            .extra_letter_spacing(0.8)
                            .color(palette.text_secondary),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let count = self
                            .properties
                            .iter()
                            .filter(|p| p.category == ControlCategory::ProcAmp && p.supported)
                            .count();
                        ui.label(
                            egui::RichText::new(format!("{count} ativos"))
                                .size(10.5)
                                .color(palette.text_muted),
                        );
                    });
                });

                ui.add_space(8.0);

                // Controle segmentado de Balanço de Branco
                let current_wb = self
                    .properties
                    .iter()
                    .find(|p| p.category == ControlCategory::ProcAmp && p.prop_id == 7)
                    .map(|p| (p.value, p.is_auto()))
                    .unwrap_or((4000, true));

                let mut wb_preset_clicked: Option<(i32, &'static str)> = None;
                let mut wb_auto_clicked = false;

                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Temperatura de Cor")
                            .size(11.5)
                            .color(palette.text_secondary),
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        egui::Frame::NONE
                            .fill(palette.bg_surface)
                            .corner_radius(egui::CornerRadius::same(6))
                            .stroke(egui::Stroke::new(1.0, palette.border_subtle))
                            .inner_margin(egui::Margin::same(2))
                            .show(ui, |ui| {
                                ui.with_layout(
                                    egui::Layout::left_to_right(egui::Align::Center),
                                    |ui| {
                                        ui.spacing_mut().item_spacing.x = 2.0;

                                        if segmented_pill(ui, "Auto", current_wb.1, palette)
                                            .on_hover_text("Balanço de Branco Automático")
                                            .clicked()
                                        {
                                            wb_auto_clicked = true;
                                        }

                                        for (k, lbl) in [
                                            (3200, "3200K"),
                                            (4500, "4500K"),
                                            (5500, "5500K"),
                                            (6500, "6500K"),
                                        ] {
                                            let active =
                                                !current_wb.1 && (current_wb.0 - k).abs() < 150;
                                            if segmented_pill(ui, lbl, active, palette).clicked() {
                                                wb_preset_clicked = Some((k, lbl));
                                            }
                                        }
                                    },
                                );
                            });
                    });
                });

                if let Some((kelvin, lbl)) = wb_preset_clicked {
                    self.apply_white_balance_preset(kelvin, lbl);
                }
                if wb_auto_clicked {
                    self.apply_white_balance_auto();
                }

                ui.add_space(6.0);
                paint_subtle_divider(ui, palette.border_subtle);

                // Lista limpa de propriedades IAMVideoProcAmp
                let mut changed_indices = Vec::new();
                let show_unsupported = self.show_unsupported;
                let visible_indices: Vec<usize> = self
                    .properties
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| {
                        p.category == ControlCategory::ProcAmp && (p.supported || show_unsupported)
                    })
                    .map(|(idx, _)| idx)
                    .collect();

                for (pos, idx) in visible_indices.iter().enumerate() {
                    if let Some(prop) = self.properties.get_mut(*idx) {
                        if render_refined_property_row(ui, prop, palette) {
                            changed_indices.push(*idx);
                        }
                        if pos + 1 < visible_indices.len() {
                            paint_subtle_divider(ui, palette.border_subtle);
                        }
                    }
                }

                self.apply_changed_properties(changed_indices);
            });
    }

    /// Renderiza o card "ÓPTICA, EXPOSIÇÃO, FOCO E PTZ" (`IAMCameraControl`).
    fn render_optics_ptz_block(&mut self, ui: &mut egui::Ui, palette: &ThemePalette) {
        egui::Frame::NONE
            .fill(palette.bg_card)
            .corner_radius(egui::CornerRadius::same(8))
            .stroke(egui::Stroke::new(1.0, palette.border_subtle))
            .inner_margin(egui::Margin::symmetric(14, 10))
            .show(ui, |ui| {
                let mut center_ptz = false;

                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("ÓPTICA, EXPOSIÇÃO, FOCO E PTZ")
                            .strong()
                            .size(11.0)
                            .extra_letter_spacing(0.8)
                            .color(palette.text_secondary),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new("Centralizar PTZ")
                                        .size(10.5)
                                        .color(palette.text_secondary),
                                )
                                .fill(palette.bg_surface)
                                .stroke(egui::Stroke::new(1.0, palette.border_control))
                                .corner_radius(egui::CornerRadius::same(5)),
                            )
                            .on_hover_text("Centralizar Pan, Tilt e Zoom nos padrões")
                            .clicked()
                        {
                            center_ptz = true;
                        }

                        let count = self
                            .properties
                            .iter()
                            .filter(|p| p.category == ControlCategory::CameraControl && p.supported)
                            .count();
                        ui.label(
                            egui::RichText::new(format!("{count} ativos"))
                                .size(10.5)
                                .color(palette.text_muted),
                        );
                    });
                });

                if center_ptz {
                    let mut had_error = false;
                    for prop in &mut self.properties {
                        if prop.category == ControlCategory::CameraControl
                            && (prop.prop_id == 0 || prop.prop_id == 1 || prop.prop_id == 3)
                            && prop.supported
                        {
                            prop.value = prop.default_val;
                            if self.session.apply_property(prop).is_err() {
                                had_error = true;
                            }
                        }
                    }
                    self.status_message = if had_error {
                        "PTZ centralizado com avisos do driver".to_string()
                    } else {
                        "Pan, Tilt e Zoom centralizados".to_string()
                    };
                    self.status_is_error = had_error;
                }

                ui.add_space(6.0);
                paint_subtle_divider(ui, palette.border_subtle);

                // Lista limpa de propriedades IAMCameraControl
                let mut changed_indices = Vec::new();
                let show_unsupported = self.show_unsupported;
                let visible_indices: Vec<usize> = self
                    .properties
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| {
                        p.category == ControlCategory::CameraControl
                            && (p.supported || show_unsupported)
                    })
                    .map(|(idx, _)| idx)
                    .collect();

                for (pos, idx) in visible_indices.iter().enumerate() {
                    if let Some(prop) = self.properties.get_mut(*idx) {
                        if render_refined_property_row(ui, prop, palette) {
                            changed_indices.push(*idx);
                        }
                        if pos + 1 < visible_indices.len() {
                            paint_subtle_divider(ui, palette.border_subtle);
                        }
                    }
                }

                self.apply_changed_properties(changed_indices);
            });
    }

    /// Aplica em lote as propriedades modificadas pelo usuário no frame atual e atualiza o rodapé.
    fn apply_changed_properties(&mut self, changed_indices: Vec<usize>) {
        for idx in changed_indices {
            if let Some(prop) = self.properties.get_mut(idx) {
                match self.session.apply_property(prop) {
                    Ok(()) => {
                        self.status_message = format!(
                            "{}: {}{}",
                            prop.name_pt,
                            prop.formatted_value(),
                            if prop.is_auto() { " (Auto)" } else { "" }
                        );
                        self.status_is_error = false;
                    }
                    Err(err) => {
                        self.status_message = err;
                        self.status_is_error = true;
                    }
                }
            }
        }
    }
}

/// Desenha uma linha divisória horizontal sutil de `1px` entre itens de um card.
fn paint_subtle_divider(ui: &mut egui::Ui, color: egui::Color32) {
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter().line_segment(
        [
            egui::pos2(rect.left(), rect.center().y),
            egui::pos2(rect.right(), rect.center().y),
        ],
        egui::Stroke::new(1.0, color),
    );
}

/// Botão em pílula compacto para grupos segmentados (Balanço de Branco e Anti-Flicker).
fn segmented_pill(
    ui: &mut egui::Ui,
    label: &str,
    active: bool,
    palette: &ThemePalette,
) -> egui::Response {
    let fill = if active {
        palette.accent
    } else {
        egui::Color32::TRANSPARENT
    };
    let text_color = if active {
        palette.on_accent
    } else {
        palette.text_secondary
    };

    ui.add(
        egui::Button::new(egui::RichText::new(label).size(10.5).color(text_color))
            .fill(fill)
            .stroke(egui::Stroke::NONE)
            .corner_radius(egui::CornerRadius::same(4))
            .min_size(egui::vec2(38.0, 20.0)),
    )
}

/// Renderiza uma linha minimalista e alinhada para uma propriedade da câmera.
///
/// Retorna `true` caso o usuário tenha alterado o valor ou o modo (Auto/Manual) neste frame.
fn render_refined_property_row(
    ui: &mut egui::Ui,
    prop: &mut CameraProperty,
    palette: &ThemePalette,
) -> bool {
    let mut changed = false;

    egui::Frame::NONE
        .inner_margin(egui::Margin::symmetric(2, 5))
        .show(ui, |ui| {
            let total_w = ui.available_width();
            let label_w = 148.0;
            let right_zone_w = 152.0;
            let middle_w = (total_w - label_w - right_zone_w - 12.0).max(110.0);

            ui.horizontal(|ui| {
                // 1. Coluna esquerda: indicador sutil de modificação + rótulo limpo
                let label_color = if prop.supported {
                    palette.text_primary
                } else {
                    palette.text_muted
                };
                ui.allocate_ui_with_layout(
                    egui::vec2(label_w, 22.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        let (dot_rect, _) =
                            ui.allocate_exact_size(egui::vec2(6.0, 6.0), egui::Sense::hover());
                        if prop.is_modified() {
                            ui.painter()
                                .circle_filled(dot_rect.center(), 2.5, palette.accent);
                        }
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(&prop.name_pt)
                                    .size(11.5)
                                    .color(label_color),
                            )
                            .truncate(),
                        )
                        .on_hover_text(format!("{} — {}", prop.name_tech, prop.description));
                    },
                );

                if !prop.supported {
                    ui.label(
                        egui::RichText::new("Não suportado pela câmera")
                            .size(10.5)
                            .italics()
                            .color(palette.text_muted),
                    );
                    return;
                }

                // 2. Coluna central: controle interativo refinado
                ui.allocate_ui_with_layout(
                    egui::vec2(middle_w, 22.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| match prop.widget_kind() {
                        ControlWidgetKind::PowerLineFreq => {
                            egui::Frame::NONE
                                .fill(palette.bg_surface)
                                .corner_radius(egui::CornerRadius::same(6))
                                .stroke(egui::Stroke::new(1.0, palette.border_subtle))
                                .inner_margin(egui::Margin::same(2))
                                .show(ui, |ui| {
                                    ui.spacing_mut().item_spacing.x = 2.0;
                                    for (val, label) in [(0, "Off"), (1, "50 Hz"), (2, "60 Hz")] {
                                        if val >= prop.min
                                            && val <= prop.max
                                            && segmented_pill(ui, label, prop.value == val, palette)
                                                .clicked()
                                        {
                                            prop.value = val;
                                            changed = true;
                                        }
                                    }
                                });
                        }
                        ControlWidgetKind::Toggle => {
                            let mut is_on = prop.value != 0;
                            if modern_toggle_switch(
                                ui,
                                &mut is_on,
                                palette.accent,
                                palette.switch_off,
                                palette.switch_knob,
                                palette.border_control,
                            ) {
                                prop.value = i32::from(is_on);
                                prop.current_flags = FLAG_MANUAL;
                                changed = true;
                            }
                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new(if is_on { "Ativado" } else { "Desativado" })
                                    .size(11.0)
                                    .color(palette.text_secondary),
                            );
                        }
                        _ => {
                            let manual_enabled = !prop.is_auto();
                            if ui
                                .add_enabled(
                                    manual_enabled,
                                    egui::Button::new(
                                        egui::RichText::new("−")
                                            .size(11.0)
                                            .color(palette.text_secondary),
                                    )
                                    .min_size(egui::vec2(20.0, 20.0))
                                    .corner_radius(egui::CornerRadius::same(4)),
                                )
                                .on_hover_text(format!("Diminuir (-{})", prop.step))
                                .clicked()
                            {
                                prop.value = (prop.value - prop.step).clamp(prop.min, prop.max);
                                prop.current_flags = FLAG_MANUAL;
                                changed = true;
                            }

                            let slider_w = (middle_w - 56.0).max(64.0);
                            ui.spacing_mut().slider_width = slider_w;

                            let slider = egui::Slider::new(&mut prop.value, prop.min..=prop.max)
                                .step_by(prop.step.max(1) as f64)
                                .show_value(false);

                            if ui.add_enabled(manual_enabled, slider).changed() {
                                prop.current_flags = FLAG_MANUAL;
                                changed = true;
                            }

                            if ui
                                .add_enabled(
                                    manual_enabled,
                                    egui::Button::new(
                                        egui::RichText::new("+")
                                            .size(11.0)
                                            .color(palette.text_secondary),
                                    )
                                    .min_size(egui::vec2(20.0, 20.0))
                                    .corner_radius(egui::CornerRadius::same(4)),
                                )
                                .on_hover_text(format!("Aumentar (+{})", prop.step))
                                .clicked()
                            {
                                prop.value = (prop.value + prop.step).clamp(prop.min, prop.max);
                                prop.current_flags = FLAG_MANUAL;
                                changed = true;
                            }
                        }
                    },
                );

                // 3. Coluna direita: badge de valor sóbrio, checkbox Auto e botão reset vetorial
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    egui::Frame::NONE
                        .fill(palette.bg_badge)
                        .corner_radius(egui::CornerRadius::same(4))
                        .stroke(egui::Stroke::new(1.0, palette.border_subtle))
                        .inner_margin(egui::Margin::symmetric(6, 2))
                        .show(ui, |ui| {
                            ui.add_sized(
                                [62.0, 16.0],
                                egui::Label::new(
                                    egui::RichText::new(prop.formatted_value())
                                        .monospace()
                                        .size(10.5)
                                        .color(if prop.is_modified() {
                                            palette.text_primary
                                        } else {
                                            palette.text_secondary
                                        }),
                                ),
                            );
                        });

                    if prop.supports_auto() {
                        let mut is_auto = prop.is_auto();
                        let auto_color = if is_auto {
                            palette.text_primary
                        } else {
                            palette.text_muted
                        };
                        if ui
                            .checkbox(
                                &mut is_auto,
                                egui::RichText::new("Auto").size(10.5).color(auto_color),
                            )
                            .on_hover_text("Alternar modo Automático / Manual")
                            .changed()
                        {
                            prop.current_flags = if is_auto { FLAG_AUTO } else { FLAG_MANUAL };
                            changed = true;
                        }
                    }

                    if prop.is_modified()
                        && icon_button_reset(ui, palette.bg_hover, palette.text_muted)
                            .on_hover_text(format!("Restaurar padrão ({})", prop.default_val))
                            .clicked()
                    {
                        prop.value = prop.default_val;
                        if prop.default_is_auto() {
                            prop.current_flags = FLAG_AUTO;
                        } else if prop.supports_manual() {
                            prop.current_flags = FLAG_MANUAL;
                        }
                        changed = true;
                    }
                });
            });
        });

    changed
}

fn main() -> eframe::Result {
    #[cfg(target_os = "linux")]
    {
        // Comandos de diagnóstico/autoteste não abrem janela nem iniciam stream.
        if let crate::cli::CliOutcome::Exit(code) = crate::cli::handle_args() {
            std::process::exit(code);
        }
    }

    let viewport = egui::ViewportBuilder::default()
        .with_title("MyWebCam")
        .with_icon(load_window_icon())
        .with_inner_size([560.0, 760.0])
        .with_min_inner_size([490.0, 560.0]);

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "MyWebCam",
        options,
        Box::new(|cc| Ok(Box::new(MyWebCamApp::new(cc)))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::CameraDeviceInfo;

    fn dev(name: &str) -> CameraDeviceInfo {
        CameraDeviceInfo {
            index: 0,
            friendly_name: name.to_string(),
            has_proc_amp: true,
            has_cam_ctrl: false,
            supported_count: 5,
        }
    }

    // Achado 1: o perfil é salvo por chave estável, então a restauração precisa
    // comparar a mesma chave (e ainda aceitar perfis antigos gravados pelo nome).
    #[test]
    fn restaura_perfil_pela_chave_estavel_salva() {
        let devices = vec![dev("HD WebCam"), dev("Integrated Camera")];
        let keys = ["linux:usb-Cam-A".to_string(), "linux:usb-Cam-B".to_string()];
        assert_eq!(
            find_saved_camera_index(Some("linux:usb-Cam-B"), &devices, |i| keys[i].clone()),
            Some(1),
            "perfil salvo com chave by-id deve ser restaurado"
        );
    }

    #[test]
    fn aceita_nome_amigavel_legado() {
        // Formato antigo (e do Windows): o arquivo guardava o nome amigável.
        let devices = vec![dev("HD WebCam"), dev("Integrated Camera")];
        assert_eq!(
            find_saved_camera_index(Some("Integrated Camera"), &devices, |_| "linux:x"
                .to_string()),
            Some(1)
        );
    }

    #[test]
    fn nome_amigavel_repetido_nao_impede_match_pela_chave() {
        let devices = vec![dev("HD WebCam"), dev("HD WebCam#2")];
        let keys = ["linux:usb-Cam-A".to_string(), "linux:usb-Cam-B".to_string()];
        assert_eq!(
            find_saved_camera_index(Some("linux:usb-Cam-B"), &devices, |i| keys[i].clone()),
            Some(1)
        );
    }

    #[test]
    fn perfil_de_camera_ausente_nao_seleciona_outra_camera() {
        let devices = vec![dev("HD WebCam")];
        assert_eq!(
            find_saved_camera_index(Some("linux:usb-Desconectada"), &devices, |_| {
                "linux:usb-Cam-A".to_string()
            }),
            None
        );
        assert_eq!(
            find_saved_camera_index(None, &devices, |_| "linux:x".to_string()),
            None
        );
    }
}
