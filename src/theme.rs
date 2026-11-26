//! Paletas corporativas minimalistas e configuração visual dos modos Escuro e Claro.
//!
//! - **Modo Escuro**: Grafite neutro com destaque **Azul Aço corporativo**.
//! - **Modo Claro**: **Monocromático Grafite/Branco** ultra minimalista estilo estúdio.

use eframe::egui;

/// Conjunto semântico de cores corporativas da interface do MyWebCam.
#[derive(Clone, Copy)]
pub struct ThemePalette {
    pub bg_main: egui::Color32,
    pub bg_header_footer: egui::Color32,
    pub bg_card: egui::Color32,
    pub bg_surface: egui::Color32,
    pub bg_hover: egui::Color32,
    pub bg_badge: egui::Color32,
    pub border_subtle: egui::Color32,
    pub border_control: egui::Color32,
    pub text_primary: egui::Color32,
    pub text_secondary: egui::Color32,
    pub text_muted: egui::Color32,
    /// Cor principal de destaque (Azul Aço no escuro; Grafite Carvão no claro).
    pub accent: egui::Color32,
    /// Cor de texto/ícone renderizado sobre fundos preenchidos com `accent`.
    pub on_accent: egui::Color32,
    /// Indicador sutil de status positivo/ativo.
    pub status_ok: egui::Color32,
    /// Indicador de alerta/erro discreto.
    pub status_err: egui::Color32,
    /// Fundo do switch quando desativado.
    pub switch_off: egui::Color32,
    /// Cor da esfera interna do switch.
    pub switch_knob: egui::Color32,
}

impl ThemePalette {
    /// Constrói a paleta correspondente ao tema ativo (`true` = Escuro Azul Aço, `false` = Claro Monocromático Estúdio).
    pub fn from_dark_mode(is_dark: bool) -> Self {
        if is_dark {
            // Modo Escuro: Grafite neutro refinado + Azul Aço corporativo
            Self {
                bg_main: egui::Color32::from_rgb(15, 17, 21),          // #0F1115
                bg_header_footer: egui::Color32::from_rgb(19, 22, 28), // #13161C
                bg_card: egui::Color32::from_rgb(22, 26, 33),          // #161A21
                bg_surface: egui::Color32::from_rgb(29, 34, 44),       // #1D222C
                bg_hover: egui::Color32::from_rgb(36, 43, 56),         // #242B38
                bg_badge: egui::Color32::from_rgb(17, 20, 26),         // #11141A
                border_subtle: egui::Color32::from_rgb(36, 42, 54),    // #242A36
                border_control: egui::Color32::from_rgb(48, 56, 72),   // #303848
                text_primary: egui::Color32::from_rgb(236, 240, 247),  // #ECF0F7
                text_secondary: egui::Color32::from_rgb(168, 179, 198),// #A8B3C6
                text_muted: egui::Color32::from_rgb(107, 118, 138),    // #6B768A
                accent: egui::Color32::from_rgb(59, 130, 246),         // #3B82F6 (Azul Aço)
                on_accent: egui::Color32::WHITE,
                status_ok: egui::Color32::from_rgb(59, 130, 246),      // Azul Aço consistente
                status_err: egui::Color32::from_rgb(224, 92, 92),      // Vermelho sóbrio
                switch_off: egui::Color32::from_rgb(42, 49, 62),
                switch_knob: egui::Color32::from_rgb(241, 245, 249),
            }
        } else {
            // Modo Claro: Monocromático Grafite/Branco ultra minimalista estilo estúdio
            Self {
                bg_main: egui::Color32::from_rgb(244, 245, 247),       // #F4F5F7
                bg_header_footer: egui::Color32::from_rgb(255, 255, 255),
                bg_card: egui::Color32::from_rgb(255, 255, 255),       // #FFFFFF
                bg_surface: egui::Color32::from_rgb(241, 242, 245),    // #F1F2F5
                bg_hover: egui::Color32::from_rgb(231, 233, 238),      // #E7E9EE
                bg_badge: egui::Color32::from_rgb(245, 246, 248),      // #F5F6F8
                border_subtle: egui::Color32::from_rgb(228, 231, 236), // #E4E7EC
                border_control: egui::Color32::from_rgb(208, 213, 221),// #D0D5DD
                text_primary: egui::Color32::from_rgb(24, 24, 27),     // #18181B (Grafite)
                text_secondary: egui::Color32::from_rgb(82, 82, 91),   // #52525B
                text_muted: egui::Color32::from_rgb(138, 143, 152),    // #8A8F98
                accent: egui::Color32::from_rgb(24, 24, 27),           // #18181B (Monocromático)
                on_accent: egui::Color32::WHITE,
                status_ok: egui::Color32::from_rgb(39, 39, 42),        // Grafite sóbrio
                status_err: egui::Color32::from_rgb(185, 28, 28),      // Vermelho editorial
                switch_off: egui::Color32::from_rgb(212, 215, 222),
                switch_knob: egui::Color32::WHITE,
            }
        }
    }
}

/// Configura os estilos globais do `egui` (tipografia, espaçamento, widgets e seleção).
pub fn apply_theme_visuals(ctx: &egui::Context, is_dark: bool) {
    let p = ThemePalette::from_dark_mode(is_dark);

    let mut style = (*ctx.global_style()).clone();
    style.spacing.item_spacing = egui::vec2(6.0, 4.0);
    style.spacing.button_padding = egui::vec2(8.0, 3.0);
    style.spacing.slider_rail_height = 4.0;
    style.spacing.combo_height = 240.0;
    ctx.set_global_style(style);

    let mut visuals = if is_dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };

    visuals.panel_fill = p.bg_main;
    visuals.window_fill = p.bg_card;
    visuals.extreme_bg_color = p.bg_badge;
    visuals.faint_bg_color = p.bg_surface;
    visuals.window_stroke = egui::Stroke::new(1.0, p.border_subtle);
    visuals.window_corner_radius = egui::CornerRadius::same(8);

    visuals.widgets.noninteractive.bg_fill = p.bg_card;
    visuals.widgets.noninteractive.weak_bg_fill = p.bg_surface;
    visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, p.border_subtle);
    visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0, p.text_primary);
    visuals.widgets.noninteractive.corner_radius = egui::CornerRadius::same(6);

    visuals.widgets.inactive.bg_fill = p.bg_surface;
    visuals.widgets.inactive.weak_bg_fill = p.bg_surface;
    visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, p.border_control);
    visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0, p.text_primary);
    visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(6);

    visuals.widgets.hovered.bg_fill = p.bg_hover;
    visuals.widgets.hovered.weak_bg_fill = p.bg_hover;
    visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, p.accent);
    visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0, p.text_primary);
    visuals.widgets.hovered.corner_radius = egui::CornerRadius::same(6);

    visuals.widgets.active.bg_fill = p.accent;
    visuals.widgets.active.weak_bg_fill = p.accent;
    visuals.widgets.active.bg_stroke = egui::Stroke::new(1.0, p.accent);
    visuals.widgets.active.fg_stroke = egui::Stroke::new(1.2, p.on_accent);
    visuals.widgets.active.corner_radius = egui::CornerRadius::same(6);

    visuals.selection.bg_fill = p.accent;
    visuals.selection.stroke = egui::Stroke::new(1.0, p.on_accent);

    ctx.set_visuals(visuals);
}
