//! Aki-styled parameter controls: the ramp-gradient slider (§12.6/§12.7),
//! the segmented selector for enum parameters (§12.4), and the boolean pill
//! switch. All interaction goes through nih-plug's `ParamSetter` so hosts see
//! begin/set/end gesture groups (automation-friendly).
//!
//! Paint colors come exclusively from [`crate::gui::theme::pal`]. Every size
//! is multiplied by the current UI zoom so text and controls grow together.

use crate::gui::paint;
use crate::gui::theme::{self, radius};
use nih_plug::prelude::{FloatParam, IntParam, Param, ParamSetter};
use nih_plug_egui::egui::{self, Align2, Color32, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};

/// Width of the monospace value readout on the right of a slider row
/// (design points at 100% zoom).
const READOUT_WIDTH: f32 = 88.0;
/// Slider row height (design points at 100% zoom).
const SLIDER_ROW_HEIGHT: f32 = 30.0;
/// Slider track thickness (§12.7 progress rail), design points at 100%.
const TRACK_HEIGHT: f32 = 8.0;
/// Gap between the track end and the readout value.
const READOUT_GAP: f32 = 8.0;

// ---------------------------------------------------------------------------
// Pure interaction math (unit-tested below)
// ---------------------------------------------------------------------------

/// Clamp to the normalized range.
fn clamp01(v: f32) -> f32 {
    v.clamp(0.0, 1.0)
}

/// Map a pointer x position inside `rect` to a normalized value.
fn pointer_to_norm(x: f32, rect: Rect) -> f32 {
    if rect.width() <= 0.0 {
        return 0.5;
    }
    clamp01((x - rect.left()) / rect.width())
}

/// Fine-grained (shift-held) dragging: move relative to the grab point at 1/5
/// speed instead of jumping to the pointer.
fn fine_adjust(start_norm: f32, grab_norm: f32, pointer_norm: f32, fine: bool) -> f32 {
    if fine {
        clamp01(start_norm + (pointer_norm - grab_norm) * 0.2)
    } else {
        pointer_norm
    }
}

/// Normalized anchor where a slider's fill grows from, or `None` for a
/// left-anchored bar.
///
/// A bipolar range (spanning zero) grows from the 0-valued point. Gain-like
/// dB parameters are stored as linear gain (> 0), so their neutral 0 dB
/// point is plain `1.0` (unity gain) and is normalized through the
/// parameter's own range — e.g. ±30 dB centred at 0.5, or a −24…+6 dB range
/// where 0 dB sits at 0.8. `normalize` maps a plain value to 0..1.
pub(crate) fn neutral_anchor(min: f32, max: f32, unit: &str, normalize: impl Fn(f32) -> f32) -> Option<f32> {
    let plain = if is_bipolar(min, max) {
        Some(0.0) // dB or plain bipolar range: neutral at zero
    } else if unit.trim() == "dB" && min > 0.0 && max > 0.0 {
        Some(1.0) // dB stored as linear gain: 0 dB = unity gain 1.0
    } else {
        None
    };
    plain.map(|p| clamp01(normalize(p)))
}

/// True when a range spans zero (bipolar in its plain storage units).
fn is_bipolar(min: f32, max: f32) -> bool {
    min < 0.0 && max > 0.0
}

/// Wheel notch → normalized delta. Shift = fine steps.
fn scroll_step(delta_y: f32, fine: bool) -> f32 {
    let coarse = if fine { 0.005 } else { 0.02 };
    if delta_y == 0.0 {
        0.0
    } else if delta_y > 0.0 {
        coarse
    } else {
        -coarse
    }
}

/// Sum the raw vertical wheel delta from this frame's `MouseWheel` events.
///
/// Reads the event's own `delta.y` rather than `InputState::raw_scroll_delta`:
/// egui rewrites shift-held wheels into horizontal scrolling (`delta.x + y`,
/// `delta.y = 0`) before filling `raw_scroll_delta`, which made Shift+wheel
/// fine-tuning dead. The original events keep their vertical component.
fn wheel_delta_y(events: &[egui::Event]) -> f32 {
    events
        .iter()
        .filter_map(|event| match event {
            egui::Event::MouseWheel { delta, .. } => Some(delta.y),
            _ => None,
        })
        .sum()
}

/// Does the slider take over the wheel at `pointer`? The whole slider row
/// (track + readout) captures the wheel so hovering a slider never scrolls the
/// surrounding parameter list.
fn slider_captures_wheel(row_rect: Rect, pointer: Option<Pos2>) -> bool {
    pointer.is_some_and(|pt| row_rect.contains(pt))
}

/// True when a drag may start: the press must have landed on the track.
/// Presses in the readout zone must never drag the handle to an extreme.
fn drag_may_start(press_origin: Option<Pos2>, track_rect: Rect) -> bool {
    press_origin.is_some_and(|pt| track_rect.contains(pt))
}

/// Keyboard adjustment direction for a focused slider: Left/Right decrement /
/// increment; anything else returns 0.
fn keyboard_step_dir(presses: impl IntoIterator<Item = egui::Key>) -> i32 {
    let mut dir = 0i32;
    for key in presses {
        match key {
            egui::Key::ArrowRight => dir += 1,
            egui::Key::ArrowLeft => dir -= 1,
            _ => {}
        }
    }
    dir
}

// ---------------------------------------------------------------------------
// Slider
// ---------------------------------------------------------------------------

/// The gesture callback: [`SliderGesture::Begin`] before a gesture starts,
/// [`SliderGesture::Set`] for each value update, [`SliderGesture::End`] when
/// the gesture finishes. Maps to `ParamSetter::begin/set/end`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SliderGesture {
    Begin,
    Set,
    End,
}

/// Memory record of an in-progress drag: grab position and starting value.
#[derive(Clone, Copy)]
struct SliderDrag {
    grab_norm: f32,
    start_value: f32,
}

/// One slider row: ramp-gradient fill on a slim rail + monospace readout.
///
/// * `value` — current normalized value (re-read every frame by the caller)
/// * `default` — normalized default (double-click resets to it)
/// * `anchor` — normalized neutral point the fill grows from (0 dB for dB
///   parameters, 0 for bipolar ranges); `None` fills from the left
/// * `readout` — preformatted value text (parameter formatters handle units)
/// * `apply` — gesture callback into the host setter
pub fn param_slider(
    ui: &mut egui::Ui,
    value: f32,
    default: f32,
    anchor: Option<f32>,
    readout: &str,
    mut apply: impl FnMut(SliderGesture, f32),
) -> egui::Response {
    let p = theme::pal();
    let s = theme::font_zoom();
    let row_h = SLIDER_ROW_HEIGHT * s;
    let track_h = TRACK_HEIGHT * s;
    let readout_w = READOUT_WIDTH * s;
    let avail = ui.available_width();
    let (row_rect, row_resp) =
        ui.allocate_exact_size(Vec2::new(avail, row_h), Sense::click_and_drag());

    // Readout zone on the right; track takes the rest.
    let track_rect = Rect::from_min_max(
        Pos2::new(row_rect.left(), row_rect.center().y - track_h * 0.5),
        Pos2::new(
            row_rect.right() - readout_w - READOUT_GAP * s,
            row_rect.center().y + track_h * 0.5,
        ),
    );
    let readout_pos = Pos2::new(row_rect.right(), row_rect.center().y);

    let pointer = ui.input(|i| i.pointer.hover_pos());
    let shift = ui.input(|i| i.modifiers.shift);

    // ── Interaction ──────────────────────────────────────────────────────
    let drag_id = ui.id().with("akifx_slider_grab");
    let mut new_value = value;

    if row_resp.drag_started() {
        // Only a press that landed on the track may start a value drag; a
        // press in the readout zone stays inert (no jump to an extreme).
        let press_origin = ui.input(|i| i.pointer.press_origin());
        if drag_may_start(press_origin, track_rect) {
            let origin = press_origin.unwrap_or(row_rect.center());
            let grab = pointer_to_norm(origin.x, track_rect);
            ui.memory_mut(|m| {
                m.data.insert_temp(
                    drag_id,
                    SliderDrag {
                        grab_norm: grab,
                        start_value: value,
                    },
                )
            });
            apply(SliderGesture::Begin, grab);
            new_value = fine_adjust(value, grab, grab, shift);
            apply(SliderGesture::Set, new_value);
        }
    } else if row_resp.dragged() {
        if let (Some(pt), Some(drag)) = (
            pointer,
            ui.memory(|m| m.data.get_temp::<SliderDrag>(drag_id)),
        ) {
            let pointer_norm = pointer_to_norm(pt.x, track_rect);
            new_value = if shift {
                fine_adjust(drag.start_value, drag.grab_norm, pointer_norm, true)
            } else {
                pointer_norm
            };
            apply(SliderGesture::Set, new_value);
        }
    }
    if row_resp.drag_stopped()
        && ui.memory(|m| m.data.get_temp::<SliderDrag>(drag_id)).is_some()
    {
        apply(SliderGesture::End, new_value);
        ui.memory_mut(|m| m.data.remove::<SliderDrag>(drag_id));
    }

    // Double-click resets to the default value (anywhere on the row).
    if row_resp.double_clicked() {
        apply(SliderGesture::Begin, default);
        apply(SliderGesture::Set, default);
        apply(SliderGesture::End, default);
        new_value = default;
    }

    // Keyboard: Left/Right adjust while focused (Shift = fine steps). Lock the
    // horizontal arrows so egui does not move focus to a neighbour instead.
    if row_resp.has_focus() {
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                row_resp.id,
                egui::EventFilter {
                    horizontal_arrows: true,
                    ..Default::default()
                },
            )
        });
        let dir = ui.input(|i| {
            keyboard_step_dir(i.events.iter().filter_map(|event| match event {
                egui::Event::Key {
                    key,
                    pressed: true,
                    ..
                } => Some(*key),
                _ => None,
            }))
        });
        if dir != 0 {
            let step = scroll_step(dir as f32, shift);
            new_value = clamp01(value + step);
            apply(SliderGesture::Begin, new_value);
            apply(SliderGesture::Set, new_value);
            apply(SliderGesture::End, new_value);
        }
    }

    // Scroll wheel steps while hovering (Shift = fine). Vertical wheel delta
    // comes from the raw MouseWheel events, so Shift+wheel still reads as a
    // vertical notch. While the pointer rests on a slider row the smooth
    // scroll delta is consumed every frame: egui keeps bleeding line-wheel
    // input out of an internal buffer over several frames, so a one-frame
    // clear would still let the parent ScrollArea scroll on later frames.
    let row_hovered = slider_captures_wheel(row_rect, pointer);
    if row_hovered {
        let wheel_delta = ui.input(|i| wheel_delta_y(&i.events));
        if !row_resp.dragged() {
            let step = scroll_step(wheel_delta, shift);
            if step != 0.0 {
                new_value = clamp01(value + step);
                apply(SliderGesture::Begin, new_value);
                apply(SliderGesture::Set, new_value);
                apply(SliderGesture::End, new_value);
            }
        }
        // Consume residual scroll so the enclosing ScrollArea does not move.
        ui.ctx().input_mut(|i| i.smooth_scroll_delta = Vec2::ZERO);
    }

    let shown = clamp01(new_value);

    // ── Painting ─────────────────────────────────────────────────────────
    if ui.is_rect_visible(row_rect) {
        let painter = ui.painter();

        // Rail: a visible trough (not a near-transparent wash) with a 1px
        // outline so the slider range reads against the glass card, and an
        // accent fill that contrasts clearly with the empty part of the rail.
        painter.rect_filled(track_rect, track_h * 0.5, theme::rail_trough());
        painter.rect_stroke(
            track_rect,
            track_h * 0.5,
            Stroke::new(1.0, theme::with_alpha(p.border, 0.9)),
            StrokeKind::Inside,
        );

        // Fill grows from the neutral anchor (0 dB on dB sliders, zero on
        // bipolar ranges) when there is one, else from the left end.
        let anchor = anchor.map(clamp01);
        let anchor_x = anchor
            .map(|a| track_rect.left() + track_rect.width() * a)
            .unwrap_or(track_rect.left());
        let shown_x = track_rect.left() + track_rect.width() * shown;
        let (a, b) = if shown_x >= anchor_x {
            (anchor_x, shown_x)
        } else {
            (shown_x, anchor_x)
        };
        if b - a > 0.5 {
            let fill_rect = Rect::from_min_max(Pos2::new(a, track_rect.top()), Pos2::new(b, track_rect.bottom()));
            painter.rect_filled(fill_rect, track_h * 0.5, p.accent);
        }

        // Neutral reference tick (0 dB / zero): double-stroked so it stays
        // visible both on the light trough and on top of the accent fill.
        if let Some(anchor) = anchor {
            let x = track_rect.left() + track_rect.width() * anchor;
            theme::reference_tick(
                painter,
                x,
                track_rect.top() - 3.0 * s,
                track_rect.bottom() + 3.0 * s,
                (2.5 * s).max(2.0),
            );
        }

        // Handle — grab affordance on the rail
        let handle_x = shown_x;
        let handle_center = Pos2::new(handle_x, track_rect.center().y);
        let handle_r = 7.0 * s;
        if row_hovered || row_resp.dragged() {
            paint::radial_glow(painter, handle_center, 15.0 * s, p.accent, 0.18);
        }
        painter.circle_filled(handle_center, handle_r, p.surface_1);
        let stroke_color = if row_resp.dragged() {
            p.accent_hover
        } else {
            p.accent
        };
        painter.circle_stroke(handle_center, handle_r, Stroke::new(1.75 * s, stroke_color));

        // Value readout (Plex Mono, primary text)
        painter.text(
            readout_pos,
            Align2::RIGHT_CENTER,
            readout,
            theme::mono_semibold(15.0),
            p.text_primary,
        );

        // Visible high-contrast focus ring (keyboard navigation).
        if row_resp.has_focus() {
            theme::focus_ring(painter, row_rect.shrink(1.0), egui::CornerRadius::same(radius::SM as u8));
        }
    }

    row_resp
}

/// Format a parameter's value for the slider readout with exactly one unit:
/// some formatters already embed the unit, so ask the formatter for a bare
/// value and append `Param::unit()` only when missing.
fn readout_with_unit<P: Param>(param: &P, normalized: f32) -> String {
    let text = param.normalized_value_to_string(normalized, false);
    let unit = param.unit().trim();
    if unit.is_empty() || text.trim_end().ends_with(unit) {
        text
    } else {
        format!("{text} {unit}")
    }
}

/// [`param_slider`] wired to a [`FloatParam`] through the setter.
pub fn float_slider(ui: &mut egui::Ui, setter: &ParamSetter, param: &FloatParam) -> egui::Response {
    let value = param.modulated_normalized_value();
    let default = param.default_normalized_value();
    let range = param.range();
    let anchor = neutral_anchor(range.unnormalize(0.0), range.unnormalize(1.0), param.unit(), |p| {
        range.normalize(p)
    });
    let readout = readout_with_unit(param, value);
    param_slider(ui, value, default, anchor, &readout, |g, n| match g {
        SliderGesture::Begin => setter.begin_set_parameter(param),
        SliderGesture::Set => setter.set_parameter_normalized(param, n),
        SliderGesture::End => setter.end_set_parameter(param),
    })
}

/// [`param_slider`] wired to an [`IntParam`] through the setter.
pub fn int_slider(ui: &mut egui::Ui, setter: &ParamSetter, param: &IntParam) -> egui::Response {
    let value = param.modulated_normalized_value();
    let default = param.default_normalized_value();
    let range = param.range();
    let (min, max) = (range.unnormalize(0.0), range.unnormalize(1.0));
    // Integer parameters are stored in their natural units (e.g. octaves
    // around 0); bipolar ones fill from zero like the float sliders.
    let anchor = if min < 0 && max > 0 {
        Some(range.normalize(0))
    } else {
        None
    };
    let readout = readout_with_unit(param, value);
    param_slider(ui, value, default, anchor, &readout, |g, n| match g {
        SliderGesture::Begin => setter.begin_set_parameter(param),
        SliderGesture::Set => setter.set_parameter_normalized(param, n),
        SliderGesture::End => setter.end_set_parameter(param),
    })
}

// ---------------------------------------------------------------------------
// Segmented selector (enums)
// ---------------------------------------------------------------------------

/// Segmented option row (§12.4): selected = accent 10% fill + accent border
/// and text; unselected = plain border + secondary text. Options wrap to
/// multiple rows when they do not fit.
pub fn segmented(
    ui: &mut egui::Ui,
    current: usize,
    options: &[String],
    mut select: impl FnMut(usize),
) -> egui::Response {
    let p = theme::pal();
    let s = theme::font_zoom();
    let outer = ui.response();

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0 * s;
        ui.spacing_mut().item_spacing.y = 4.0 * s;
        for (idx, label) in options.iter().enumerate() {
            let selected = idx == current;
            let pad_x = 10.0 * s;
            let text_w = ui
                .painter()
                .layout_no_wrap(label.clone(), theme::mono(14.0), Color32::WHITE)
                .size()
                .x;
            let size = Vec2::new(text_w + pad_x * 2.0, 32.0 * s);
            let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
            if resp.clicked() {
                select(idx);
            }
            if ui.is_rect_visible(rect) {
                let painter = ui.painter();
                let (fill, stroke_color, text_color) = if selected {
                    (
                        theme::with_alpha(p.accent, 0.10),
                        p.accent,
                        p.accent,
                    )
                } else {
                    (Color32::TRANSPARENT, p.border, p.text_secondary)
                };
                painter.rect_filled(rect, radius::SM, fill);
                painter.rect_stroke(rect, radius::SM, Stroke::new(1.0, stroke_color), StrokeKind::Inside);
                painter.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    label.as_str(),
                    theme::mono(14.0),
                    text_color,
                );
                if resp.has_focus() {
                    theme::focus_ring(painter, rect, egui::CornerRadius::same(radius::SM as u8));
                }
            }
        }
    });

    outer
}

// ---------------------------------------------------------------------------
// Boolean pill
// ---------------------------------------------------------------------------

/// Boolean parameter as a pill switch + ON/OFF readout.
pub fn bool_switch(ui: &mut egui::Ui, value: bool, mut toggle: impl FnMut(bool)) -> egui::Response {
    let p = theme::pal();
    let resp = ui.horizontal(|ui| {
        let switch = theme::power_toggle(ui, value);
        if switch.clicked() {
            toggle(!value);
        }
        ui.label(
            egui::RichText::new(if value { "ON" } else { "OFF" })
                .font(theme::mono_medium(13.0))
                .color(if value { p.accent } else { p.text_tertiary }),
        );
        switch
    });
    resp.inner
}

#[cfg(test)]
mod tests {
    use super::*;
    use nih_plug_egui::egui::{self, RawInput};

    #[test]
    fn pointer_mapping_is_linear_and_clamped() {
        let rect = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(100.0, 10.0));
        assert_eq!(pointer_to_norm(0.0, rect), 0.0);
        assert!((pointer_to_norm(50.0, rect) - 0.5).abs() < 1e-6);
        assert_eq!(pointer_to_norm(100.0, rect), 1.0);
        // Out-of-range clamps
        assert_eq!(pointer_to_norm(-10.0, rect), 0.0);
        assert_eq!(pointer_to_norm(200.0, rect), 1.0);
    }

    #[test]
    fn fine_adjust_moves_at_one_fifth_speed() {
        // Coarse: absolute jump
        assert!((fine_adjust(0.2, 0.3, 0.5, false) - 0.5).abs() < 1e-6);
        // Fine: start + delta/5
        assert!((fine_adjust(0.2, 0.3, 0.5, true) - 0.24).abs() < 1e-6);
        // Fine still clamps
        assert_eq!(fine_adjust(0.99, 0.0, 1.0, true), 1.0);
    }

    #[test]
    fn bipolar_detection() {
        assert!(is_bipolar(-12.0, 12.0));
        assert!(is_bipolar(-1.0, 100.0));
        assert!(!is_bipolar(0.0, 100.0));
        assert!(!is_bipolar(20.0, 20000.0));
    }

    /// Neutral anchor semantics: dB-that-are-dB centred on zero, and dB stored
    /// as linear gain (unity 1.0), both resolve to 0 dB; non-dB unipolar
    /// ranges have no neutral anchor and fill from the left.
    #[test]
    fn neutral_anchor_for_db_and_bipolar_ranges() {
        // ±30 dB stored as linear gain (Gain module): unity sits at the middle.
        let gain_min = nih_plug::util::db_to_gain(-30.0);
        let gain_max = nih_plug::util::db_to_gain(30.0);
        let gain_range = nih_plug::prelude::FloatRange::Skewed {
            min: gain_min,
            max: gain_max,
            factor: nih_plug::prelude::FloatRange::gain_skew_factor(-30.0, 30.0),
        };
        let a = neutral_anchor(
            gain_range.unnormalize(0.0),
            gain_range.unnormalize(1.0),
            " dB",
            |p| gain_range.normalize(p),
        )
        .unwrap();
        assert!((a - 0.5).abs() < 1e-3, "gain ±30 dB anchor {a} != 0.5");
        // -24..+6 dB stored in dB (Sine level): 0 dB sits at 24/30 = 0.8.
        let a = neutral_anchor(-24.0, 6.0, " dB", |p| (p + 24.0) / 30.0).unwrap();
        assert!((a - 0.8).abs() < 1e-4, "sine level anchor {a} != 0.8");
        // Plain bipolar linear range: zero at center.
        let a = neutral_anchor(-1.0, 1.0, "", |p| (p + 1.0) / 2.0).unwrap();
        assert!((a - 0.5).abs() < 1e-4);
        // Unipolar non-dB range: no anchor → fills from the left.
        assert_eq!(neutral_anchor(0.0, 1.0, "%", |p| p), None);
        assert_eq!(neutral_anchor(20.0, 20000.0, " Hz", |p| p), None);
    }

    #[test]
    fn scroll_steps() {
        assert!((scroll_step(10.0, false) - 0.02).abs() < 1e-6);
        assert!((scroll_step(-10.0, false) + 0.02).abs() < 1e-6);
        assert!((scroll_step(10.0, true) - 0.005).abs() < 1e-6);
        assert_eq!(scroll_step(0.0, false), 0.0);
    }

    #[test]
    fn wheel_delta_reads_raw_vertical_component_even_with_shift() {
        let events = vec![
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: Vec2::new(0.0, 1.0),
                modifiers: egui::Modifiers::SHIFT,
            },
            egui::Event::PointerMoved(Pos2::new(1.0, 1.0)),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: Vec2::new(0.0, -1.0),
                modifiers: egui::Modifiers::NONE,
            },
        ];
        assert_eq!(wheel_delta_y(&events), 0.0);
        let single = vec![egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: Vec2::new(0.0, 1.0),
            modifiers: egui::Modifiers::SHIFT,
        }];
        assert_eq!(wheel_delta_y(&single), 1.0);
    }

    #[test]
    fn drag_only_starts_on_track_not_readout() {
        let track = Rect::from_min_max(Pos2::new(0.0, 11.0), Pos2::new(204.0, 19.0));
        assert!(drag_may_start(Some(Pos2::new(100.0, 15.0)), track));
        // Readout zone (right of the track) never starts a value drag.
        assert!(!drag_may_start(Some(Pos2::new(280.0, 15.0)), track));
        assert!(!drag_may_start(None, track));
    }

    #[test]
    fn wheel_capture_covers_whole_row_only_when_hovered() {
        let row = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(300.0, 30.0));
        assert!(slider_captures_wheel(row, Some(Pos2::new(280.0, 15.0))));
        assert!(!slider_captures_wheel(row, Some(Pos2::new(10.0, 40.0))));
        assert!(!slider_captures_wheel(row, None));
    }

    #[test]
    fn keyboard_step_direction() {
        use egui::Key;
        assert_eq!(keyboard_step_dir([Key::ArrowRight]), 1);
        assert_eq!(keyboard_step_dir([Key::ArrowLeft]), -1);
        assert_eq!(keyboard_step_dir([Key::ArrowLeft, Key::ArrowRight]), 0);
        assert_eq!(keyboard_step_dir([Key::ArrowUp, Key::A]), 0);
    }

    // ── Headless egui behaviour tests ───────────────────────────────────

    fn pointer_button(pos: Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }
    }

    /// Headless editor-proxy: labels above and below one slider row inside a
    /// vertical ScrollArea (the same structure as the parameter panel).
    /// Records the laid-out slider row rect and reads the ScrollArea state.
    struct SliderHarness {
        ctx: egui::Context,
        time: f64,
        value: f32,
        row_rect: Rect,
        scroll_id: Option<egui::Id>,
        /// Shared with `gui::mod` tests: the UI zoom is a process-global.
        _zoom_guard: std::sync::MutexGuard<'static, ()>,
    }

    impl SliderHarness {
        fn new() -> Self {
            let guard = crate::gui::theme::ui_test_lock();
            crate::gui::theme::set_font_zoom_pct(100);
            let ctx = egui::Context::default();
            crate::gui::theme::load_test_fonts(&ctx);
            Self {
                ctx,
                time: 0.0,
                value: 0.5,
                row_rect: Rect::NOTHING,
                scroll_id: None,
                _zoom_guard: guard,
            }
        }

        fn frame(&mut self, events: Vec<egui::Event>, modifiers: egui::Modifiers) {
            self.time += 1.0 / 60.0;
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(420.0, 160.0))),
                time: Some(self.time),
                predicted_dt: 1.0 / 60.0,
                events,
                modifiers,
                ..Default::default()
            };
            let value = &mut self.value;
            let row_rect = &mut self.row_rect;
            let scroll_id = &mut self.scroll_id;
            let _ = self.ctx.run(input, |ctx| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ctx, |ui| {
                        let out = egui::ScrollArea::vertical()
                            .id_salt("test_scroll")
                            .show(ui, |ui| {
                                for i in 1..=4 {
                                    ui.label(format!("leading row {i}"));
                                }
                                let resp = param_slider(ui, *value, 0.5, None, "0.50", |g, n| {
                                    if g != SliderGesture::Begin {
                                        *value = n;
                                    }
                                });
                                *row_rect = resp.rect;
                                for i in 1..=40 {
                                    ui.label(format!("trailing row {i}"));
                                }
                            });
                        *scroll_id = Some(out.id);
                    });
            });
        }

        fn scroll_y(&self) -> f32 {
            let Some(id) = self.scroll_id else { return 0.0 };
            egui::containers::scroll_area::State::load(&self.ctx, id)
                .map(|s| s.offset.y)
                .unwrap_or(0.0)
        }
    }

    #[test]
    fn wheel_over_slider_steps_value_and_blocks_parent_scroll_across_frames() {
        let mut h = SliderHarness::new();
        // Frame 1 lays out the widgets; frame 2 makes the cursor hover the row.
        h.frame(vec![], egui::Modifiers::NONE);
        let center = h.row_rect.center();
        h.frame(vec![egui::Event::PointerMoved(center)], egui::Modifiers::NONE);
        let start = h.value;
        // One wheel notch (line unit) with the pointer inside the slider row.
        h.frame(
            vec![egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: Vec2::new(0.0, -1.0),
                modifiers: egui::Modifiers::NONE,
            }],
            egui::Modifiers::NONE,
        );
        assert!(
            (h.value - (start - 0.02)).abs() < 1e-6,
            "one coarse wheel notch must step the slider by 0.02 (got {})",
            h.value
        );
        // egui bleeds line-wheel notches out of its internal scroll buffer over
        // several frames. Keep the pointer on the slider: the parent ScrollArea
        // must not move over the next 12 frames.
        for _ in 0..12 {
            h.frame(vec![egui::Event::PointerMoved(center)], egui::Modifiers::NONE);
        }
        assert!(
            h.scroll_y().abs() < 1e-4,
            "parent ScrollArea scrolled while pointer hovered slider: {}",
            h.scroll_y()
        );
        assert_eq!(h.value, start - 0.02, "residual scroll frames must not re-trigger the wheel step");
    }

    #[test]
    fn shift_wheel_is_fine_and_parent_still_blocked() {
        let mut h = SliderHarness::new();
        h.frame(vec![], egui::Modifiers::NONE);
        let center = h.row_rect.center();
        let shift = egui::Modifiers::SHIFT;
        h.frame(vec![egui::Event::PointerMoved(center)], shift);
        let start = h.value;
        h.frame(
            vec![egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: Vec2::new(0.0, -1.0),
                modifiers: shift,
            }],
            shift,
        );
        assert!(
            (h.value - (start - 0.005)).abs() < 1e-6,
            "Shift+wheel must be a fine step of 0.005 (got {})",
            h.value
        );
        for _ in 0..12 {
            h.frame(vec![egui::Event::PointerMoved(center)], shift);
        }
        assert!(h.scroll_y().abs() < 1e-4, "parent scrolled under Shift+wheel: {}", h.scroll_y());
        assert_eq!(h.value, start - 0.005);
    }

    #[test]
    fn wheel_off_slider_still_scrolls_parent() {
        let mut h = SliderHarness::new();
        h.frame(vec![], egui::Modifiers::NONE);
        // Pointer in the label area far from the slider row.
        let away = Pos2::new(60.0, 20.0);
        h.frame(vec![egui::Event::PointerMoved(away)], egui::Modifiers::NONE);
        for _ in 0..3 {
            h.frame(
                vec![
                    egui::Event::PointerMoved(away),
                    egui::Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Line,
                        delta: Vec2::new(0.0, -1.0),
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                egui::Modifiers::NONE,
            );
        }
        assert!(h.scroll_y() > 10.0, "wheel outside the slider must scroll the list: {}", h.scroll_y());
        assert_eq!(h.value, 0.5, "wheel away from the slider must not change its value");
    }

    #[test]
    fn drag_from_readout_does_not_change_value_but_track_drag_does() {
        let mut h = SliderHarness::new();
        h.frame(vec![], egui::Modifiers::NONE);
        let row = h.row_rect;
        // Track ends READOUT_WIDTH + gap before the row's right edge; the
        // readout zone is the rightmost 88pt.
        let readout = Pos2::new(row.right() - 30.0, row.center().y);
        h.frame(vec![egui::Event::PointerMoved(readout)], egui::Modifiers::NONE);
        h.frame(vec![pointer_button(readout, true)], egui::Modifiers::NONE);
        h.frame(
            vec![egui::Event::PointerMoved(Pos2::new(row.right() - 40.0, row.center().y))],
            egui::Modifiers::NONE,
        );
        h.frame(
            vec![egui::Event::PointerMoved(Pos2::new(row.left() + 20.0, row.center().y))],
            egui::Modifiers::NONE,
        );
        h.frame(
            vec![pointer_button(Pos2::new(row.left() + 20.0, row.center().y), false)],
            egui::Modifiers::NONE,
        );
        assert_eq!(h.value, 0.5, "a drag starting in the readout zone must not jump the value");

        // Drag starting on the track sets the value from the pointer position.
        let track_w = row.width() - READOUT_WIDTH - READOUT_GAP;
        let start_pt = Pos2::new(row.left() + track_w * 0.25, row.center().y);
        let end_pt = Pos2::new(row.left() + track_w * 0.75, row.center().y);
        h.frame(vec![egui::Event::PointerMoved(start_pt)], egui::Modifiers::NONE);
        h.frame(vec![pointer_button(start_pt, true)], egui::Modifiers::NONE);
        h.frame(
            vec![egui::Event::PointerMoved(start_pt + Vec2::new(2.0, 0.0))],
            egui::Modifiers::NONE,
        );
        // Crossing the click threshold starts the drag (first dragged frame).
        h.frame(vec![egui::Event::PointerMoved(end_pt)], egui::Modifiers::NONE);
        // Subsequent dragged frame applies the pointer position.
        h.frame(vec![egui::Event::PointerMoved(end_pt)], egui::Modifiers::NONE);
        h.frame(vec![pointer_button(end_pt, false)], egui::Modifiers::NONE);
        assert!(
            (h.value - 0.75).abs() < 0.02,
            "track drag to 75% must set ~0.75 (got {})",
            h.value
        );
    }
}
