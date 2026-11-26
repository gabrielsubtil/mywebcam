//! Ícones vetoriais minimalistas e widgets refinados desenhados via `egui::Painter`.
//!
//! Elimina a dependência de emojis coloridos do sistema operacional, garantindo
//! aparência corporativa consistente e nítida em qualquer escala DPI.

use eframe::egui;
use std::f32::consts::TAU;

/// Desenha o símbolo minimalista de lente óptica da marca MyWebCam no cabeçalho.
pub fn paint_brand_icon(
    ui: &mut egui::Ui,
    size: f32,
    bg: egui::Color32,
    accent: egui::Color32,
    border: egui::Color32,
) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
    let p = ui.painter();
    let c = rect.center();

    // Base squircle
    p.rect_filled(rect, egui::CornerRadius::same((size * 0.24) as u8), bg);
    p.rect_stroke(
        rect,
        egui::CornerRadius::same((size * 0.24) as u8),
        egui::Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );

    // Anel externo da lente
    p.circle_stroke(c, size * 0.28, egui::Stroke::new(1.6, accent));
    // Núcleo da lente
    p.circle_filled(c, size * 0.12, accent);
    // Micro ponto indicador no canto superior direito
    p.circle_filled(
        egui::pos2(rect.right() - size * 0.22, rect.top() + size * 0.22),
        size * 0.055,
        accent,
    );
}

/// Botão compacto com ícone vetorial de atualizar (duas setas circulares finas).
pub fn icon_button_refresh(
    ui: &mut egui::Ui,
    size: f32,
    fill: egui::Color32,
    hover_fill: egui::Color32,
    border: egui::Color32,
    stroke_color: egui::Color32,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::click());
    let bg = if resp.hovered() { hover_fill } else { fill };
    let p = ui.painter();

    p.rect_filled(rect, egui::CornerRadius::same(6), bg);
    p.rect_stroke(
        rect,
        egui::CornerRadius::same(6),
        egui::Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );

    let c = rect.center();
    let r = size * 0.24;
    let stroke = egui::Stroke::new(1.4, stroke_color);

    // Arco circular de ~270°
    let segments = 16;
    let start_angle = -0.35_f32;
    let end_angle = start_angle + TAU * 0.78;
    let mut pts = Vec::with_capacity(segments + 1);
    for i in 0..=segments {
        let t = i as f32 / segments as f32;
        let a = start_angle + (end_angle - start_angle) * t;
        pts.push(egui::pos2(c.x + r * a.cos(), c.y + r * a.sin()));
    }
    p.add(egui::Shape::line(pts, stroke));

    // Ponta da seta no início do arco
    let tip = egui::pos2(c.x + r * start_angle.cos(), c.y + r * start_angle.sin());
    let a1 = start_angle - 2.35;
    let a2 = start_angle - 0.85;
    let len = size * 0.13;
    p.line_segment(
        [
            tip,
            egui::pos2(tip.x + len * a1.cos(), tip.y + len * a1.sin()),
        ],
        stroke,
    );
    p.line_segment(
        [
            tip,
            egui::pos2(tip.x + len * a2.cos(), tip.y + len * a2.sin()),
        ],
        stroke,
    );

    resp
}

/// Botão compacto com ícone vetorial de Sol (modo claro) ou Lua crescente (modo escuro).
pub fn icon_button_theme(
    ui: &mut egui::Ui,
    is_sun: bool,
    active: bool,
    active_bg: egui::Color32,
    hover_bg: egui::Color32,
    active_fg: egui::Color32,
    inactive_fg: egui::Color32,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(26.0, 20.0), egui::Sense::click());
    let p = ui.painter();

    if active {
        p.rect_filled(rect, egui::CornerRadius::same(4), active_bg);
    } else if resp.hovered() {
        p.rect_filled(rect, egui::CornerRadius::same(4), hover_bg);
    }

    let color = if active { active_fg } else { inactive_fg };
    let c = rect.center();

    if is_sun {
        // Círculo central + 8 raios minimalistas
        p.circle_stroke(c, 3.3, egui::Stroke::new(1.3, color));
        for i in 0..8 {
            let a = (i as f32) * (TAU / 8.0);
            let p1 = egui::pos2(c.x + 5.2 * a.cos(), c.y + 5.2 * a.sin());
            let p2 = egui::pos2(c.x + 6.8 * a.cos(), c.y + 6.8 * a.sin());
            p.line_segment([p1, p2], egui::Stroke::new(1.2, color));
        }
    } else {
        // Lua crescente limpa (círculo preenchido com recorte do fundo)
        let cutout_bg = if active {
            active_bg
        } else if resp.hovered() {
            hover_bg
        } else {
            ui.visuals().panel_fill
        };
        p.circle_filled(c, 5.2, color);
        p.circle_filled(egui::pos2(c.x + 2.4, c.y - 1.8), 4.4, cutout_bg);
    }

    resp
}

/// Botão sutil de reset individual (seta anti-horária fina).
pub fn icon_button_reset(
    ui: &mut egui::Ui,
    hover_bg: egui::Color32,
    color: egui::Color32,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::click());
    let p = ui.painter();
    if resp.hovered() {
        p.rect_filled(rect, egui::CornerRadius::same(4), hover_bg);
    }

    let c = rect.center();
    let r = 4.6_f32;
    let stroke = egui::Stroke::new(1.3, color);

    let segments = 12;
    let start_angle = -2.3_f32;
    let end_angle = 1.6_f32;
    let mut pts = Vec::with_capacity(segments + 1);
    for i in 0..=segments {
        let t = i as f32 / segments as f32;
        let a = start_angle + (end_angle - start_angle) * t;
        pts.push(egui::pos2(c.x + r * a.cos(), c.y + r * a.sin()));
    }
    p.add(egui::Shape::line(pts, stroke));

    let tip = egui::pos2(c.x + r * start_angle.cos(), c.y + r * start_angle.sin());
    p.line_segment([tip, egui::pos2(tip.x + 3.0, tip.y - 0.3)], stroke);
    p.line_segment([tip, egui::pos2(tip.x - 0.3, tip.y + 3.0)], stroke);

    resp
}

/// Toggle switch minimalista moderno em formato de pílula com animação suave.
pub fn modern_toggle_switch(
    ui: &mut egui::Ui,
    on: &mut bool,
    active_track: egui::Color32,
    inactive_track: egui::Color32,
    knob_color: egui::Color32,
    border: egui::Color32,
) -> bool {
    let desired_size = egui::vec2(34.0, 18.0);
    let (rect, mut resp) = ui.allocate_exact_size(desired_size, egui::Sense::click());

    let mut changed = false;
    if resp.clicked() {
        *on = !*on;
        changed = true;
        resp.mark_changed();
    }

    let anim = ui.ctx().animate_bool(resp.id, *on);
    let p = ui.painter();
    let radius = rect.height() * 0.5;

    let track_color = egui::Color32::from_rgba_unmultiplied(
        egui::lerp(inactive_track.r() as f32..=active_track.r() as f32, anim) as u8,
        egui::lerp(inactive_track.g() as f32..=active_track.g() as f32, anim) as u8,
        egui::lerp(inactive_track.b() as f32..=active_track.b() as f32, anim) as u8,
        255,
    );

    p.rect_filled(rect, egui::CornerRadius::same(radius as u8), track_color);
    if !*on {
        p.rect_stroke(
            rect,
            egui::CornerRadius::same(radius as u8),
            egui::Stroke::new(1.0, border),
            egui::StrokeKind::Inside,
        );
    }

    let knob_x = egui::lerp((rect.left() + radius)..=(rect.right() - radius), anim);
    p.circle_filled(
        egui::pos2(knob_x, rect.center().y),
        radius - 2.5,
        knob_color,
    );

    changed
}
