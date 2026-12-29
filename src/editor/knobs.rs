use nih_plug::prelude::*;
use nih_plug_egui::egui::{self, Color32, Pos2, Rect, Sense, Stroke, Vec2};
use std::f32::consts::PI;

/// Refined Apple-style rotary dial with smooth arc, optional live reduction halo,
/// subtle inner ring, fine-drag (Shift), and double-click reset.
pub fn rotary_knob(
    ui: &mut egui::Ui,
    setter: &ParamSetter,
    param: &FloatParam,
    label: &str,
    accent: Color32,
    size: f32,
    reduction: f32,
    dimmed: bool,
) -> egui::Response {
    let total_size = Vec2::new(size + 26.0, size + 36.0);
    let (rect, response) = ui.allocate_exact_size(total_size, Sense::click_and_drag());

    if response.drag_started() {
        setter.begin_set_parameter(param);
    }
    if response.dragged() {
        let sensitivity = if ui.input(|i| i.modifiers.shift) {
            0.0015
        } else {
            0.005
        };
        let delta = -response.drag_delta().y * sensitivity;
        let next = (param.unmodulated_normalized_value() + delta).clamp(0.0, 1.0);
        setter.set_parameter_normalized(param, next);
    }
    if response.drag_stopped() {
        setter.end_set_parameter(param);
    }
    if response.double_clicked() {
        setter.begin_set_parameter(param);
        setter.set_parameter_normalized(param, param.default_normalized_value());
        setter.end_set_parameter(param);
    }

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let center = Pos2::new(rect.center().x, rect.top() + size * 0.5 + 2.0);
        let radius = size * 0.40;
        let active_color = if dimmed {
            Color32::from_rgb(78, 82, 92)
        } else {
            accent
        };

        // Subtle elevated disc
        painter.circle_filled(center, radius, Color32::from_rgb(31, 34, 41));
        painter.circle_stroke(center, radius, Stroke::new(1.0_f32, Color32::from_rgb(52, 56, 67)));

        let start = PI * 0.75;
        let sweep = PI * 1.5;
        let norm = param.modulated_normalized_value();
        let end = start + sweep * norm;

        // Track arc
        draw_arc(
            painter,
            center,
            radius + 6.0,
            start,
            start + sweep,
            Stroke::new(3.5_f32, Color32::from_rgb(44, 48, 57)),
        );

        // Value arc
        if norm > 0.002 {
            draw_arc(
                painter,
                center,
                radius + 6.0,
                start,
                end,
                Stroke::new(3.5_f32, active_color),
            );
        }

        // Subtle outer live-reduction halo
        if reduction > 0.015 && !dimmed {
            let red_sweep = (reduction.clamp(0.0, 1.0)) * sweep * 0.45;
            draw_arc(
                painter,
                center,
                radius + 10.5,
                start + sweep - red_sweep,
                start + sweep,
                Stroke::new(1.8_f32, Color32::from_rgba_unmultiplied(240, 108, 96, 195)),
            );
        }

        // Clean dot/line indicator
        let inner = Pos2::new(
            center.x + end.cos() * (radius * 0.48),
            center.y + end.sin() * (radius * 0.48),
        );
        let outer = Pos2::new(
            center.x + end.cos() * (radius * 0.80),
            center.y + end.sin() * (radius * 0.80),
        );
        painter.line_segment([inner, outer], Stroke::new(2.2_f32, active_color));

        // Center percentage inside large hero dial
        if size >= 90.0 {
            painter.text(
                center,
                egui::Align2::CENTER_CENTER,
                param.to_string(),
                egui::FontId::monospace(15.0),
                if dimmed {
                    Color32::from_rgb(105, 110, 122)
                } else {
                    Color32::from_rgb(240, 243, 248)
                },
            );
        }

        // Label below
        painter.text(
            Pos2::new(rect.center().x, rect.bottom() - if size >= 90.0 { 10.0 } else { 17.0 }),
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(if size >= 90.0 { 13.5 } else { 11.5 }),
            if dimmed {
                Color32::from_rgb(108, 113, 125)
            } else {
                Color32::from_rgb(228, 232, 240)
            },
        );
        if size < 90.0 {
            painter.text(
                Pos2::new(rect.center().x, rect.bottom() - 4.0),
                egui::Align2::CENTER_CENTER,
                param.to_string(),
                egui::FontId::monospace(10.0),
                Color32::from_rgb(138, 145, 158),
            );
        }
    }

    response
}

fn draw_arc(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    start: f32,
    end: f32,
    stroke: Stroke,
) {
    let steps = 32;
    let pts: Vec<Pos2> = (0..=steps)
        .map(|i| {
            let t = i as f32 / steps as f32;
            let a = start + (end - start) * t;
            Pos2::new(center.x + a.cos() * radius, center.y + a.sin() * radius)
        })
        .collect();
    painter.add(egui::Shape::line(pts, stroke));
}

/// Minimalist slim vertical peak meter.
pub fn level_meter(ui: &mut egui::Ui, label: &str, level_0_to_1: f32, height: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(14.0, height + 16.0), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let bar = Rect::from_min_size(
        Pos2::new(rect.left() + 4.0, rect.top()),
        Vec2::new(6.0, height),
    );
    let painter = ui.painter();
    painter.rect_filled(bar, 3.0, Color32::from_rgb(29, 32, 39));

    let clamped = level_0_to_1.clamp(0.0, 1.0);
    let fill_h = bar.height() * clamped;
    let fill = Rect::from_min_max(
        Pos2::new(bar.left(), bar.bottom() - fill_h),
        Pos2::new(bar.right(), bar.bottom()),
    );
    let color = if clamped > 0.92 {
        Color32::from_rgb(240, 108, 96)
    } else if clamped > 0.72 {
        Color32::from_rgb(242, 180, 92)
    } else {
        Color32::from_rgb(92, 214, 162)
    };
    painter.rect_filled(fill, 3.0, color);
    painter.text(
        Pos2::new(rect.center().x, rect.bottom() - 5.0),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::monospace(9.0),
        Color32::from_rgb(112, 118, 130),
    );
}
