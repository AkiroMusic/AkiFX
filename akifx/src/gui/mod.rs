//! AkiFX egui-based plugin editor — FX Rack interface in the Aki "Aurora
//! Glass" design language.
//!
//! Title bar: brand wordmark with the signature star and eyebrow subtitle.
//! Left rack: the 11 effect modules with drag-to-reorder, power toggles, and
//! latency badges, rendered as the navigation rail.
//! Right panel: the selected module's parameter controls.
//! Footer: global bypass, master gain, output meters, latency, zoom, About.

use nih_plug::prelude::*;
use nih_plug_egui::egui::{self, Color32, CornerRadius, CursorIcon, Pos2, Rect, RichText, Stroke, StrokeKind, Vec2};
use nih_plug_egui::{create_egui_editor, resizable_window::ResizableWindow, EguiState};
use std::sync::atomic::Ordering;
use std::sync::Arc;

mod paint;
mod theme;
mod widgets;
pub mod descriptions;
pub mod state;

use crate::AkiFxParams;
use crate::SharedOrder;
use state::ModuleUiEntry;
use theme::pal;

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// Default window dimensions in design points (width, height). The physical
/// window is this multiplied by the system display scale — baseview presents
/// at one physical pixel per point, so the DPI factor must be applied here
/// as well as to the type sizes.
const DEFAULT_SIZE: (f32, f32) = (1280.0, 800.0);
/// Smallest usable editor size in design points.
const MIN_SIZE: (f32, f32) = (1040.0, 680.0);

/// The system display scale (1.0 on unscaled displays).
fn dpi() -> f32 {
    theme::system_scale_factor()
}

/// Default window size in physical pixels.
fn default_window_size() -> (u32, u32) {
    (
        (DEFAULT_SIZE.0 * dpi()).round() as u32,
        (DEFAULT_SIZE.1 * dpi()).round() as u32,
    )
}

/// Current UI zoom multiplier (shared by type sizes AND layout geometry).
fn ui_scale() -> f32 {
    theme::font_zoom()
}

/// Scale a design-point dimension by the current UI zoom.
fn sc(v: f32) -> f32 {
    v * ui_scale()
}

/// Title bar height at 100% zoom (scaled by `sc` where used).
const TOP_BAR_HEIGHT: f32 = 54.0;
/// Footer height at 100% zoom.
const FOOTER_HEIGHT: f32 = 62.0;
/// Gap between title bar / footer and the middle cards at 100% zoom.
const CARD_GAP: f32 = 8.0;
/// Rack card inner padding (matches `paint::glass_card`'s 24pt inset).
const RACK_CARD_PAD: f32 = 24.0;
/// Horizontal offset of the module name inside a rack row (design points).
const ROW_NAME_OFFSET: f32 = 102.0;
/// Gap between the truncated name and the latency badge (design points).
const ROW_BADGE_GAP: f32 = 12.0;
/// Distance of the latency badge from the row's right edge (design points).
const ROW_BADGE_INSET: f32 = 10.0;
/// Longest text a latency badge can show (5-digit window + unit).
const MAX_BADGE_TEXT: &str = "32768 smp";
/// Minimum width reserved for the parameter card at 100% zoom.
const PARAM_MIN_WIDTH: f32 = 380.0;
/// Rack row drag threshold in design points: a press must travel this far
/// before it becomes a reorder drag; anything shorter is a plain click.
const RACK_DRAG_THRESHOLD: f32 = 4.0;

/// Peak-meter display range (dBFS) and per-frame decay.
const METER_MIN_DB: f32 = -60.0;
const METER_MAX_DB: f32 = 6.0;
const METER_DECAY_DB_PER_FRAME: f32 = 1.9;

/// Compute the rack panel width for the current zoom: wide enough for the
/// longest module name plus its latency badge, but bounded so the parameter
/// card keeps at least [`PARAM_MIN_WIDTH`] and the rack never takes more than
/// 46% of the window.
fn rack_width(
    total_w: f32,
    scale: f32,
    longest_name_w: f32,
    max_badge_w: f32,
) -> f32 {
    let row_need = (ROW_NAME_OFFSET + ROW_BADGE_GAP + ROW_BADGE_INSET) * scale
        + longest_name_w
        + max_badge_w
        + 4.0 * scale;
    let needed = row_need + 2.0 * RACK_CARD_PAD * scale;
    let max_share = total_w * 0.46;
    let max_for_params = total_w - 12.0 * scale - PARAM_MIN_WIDTH * scale;
    let lower = (150.0 * scale).min(max_for_params).max(80.0);
    needed.min(max_share).min(max_for_params).max(lower)
}

// ---------------------------------------------------------------------------
// Pure helper — resolve processing order to entry references
// ---------------------------------------------------------------------------

/// Return entries in the order defined by `order_snapshot`.
///
/// `order_snapshot` is a permutation of `0..entries.len()`. Each element is
/// the index into `entries` for that position in the processing chain.
/// Invalid indices are silently filtered.
pub fn ordered_entries<'a>(
    entries: &'a [ModuleUiEntry],
    order_snapshot: &[usize],
) -> Vec<&'a ModuleUiEntry> {
    order_snapshot
        .iter()
        .filter_map(|&idx| entries.get(idx))
        .collect()
}

// ---------------------------------------------------------------------------
// T2: Keyboard navigation helper
// ---------------------------------------------------------------------------

/// Compute the next visual position in the rack given a keyboard key.
///
/// Returns a position in `0..count` clamped to valid bounds. Pure function —
/// no UI state needed.
fn next_rack_position(cur_pos: usize, count: usize, key: egui::Key) -> usize {
    use egui::Key;
    if count == 0 {
        return 0;
    }
    match key {
        Key::ArrowUp => cur_pos.saturating_sub(1),
        Key::ArrowDown => (cur_pos + 1).min(count - 1),
        Key::PageUp => cur_pos.saturating_sub(10),
        Key::PageDown => (cur_pos + 10).min(count - 1),
        Key::Home => 0,
        Key::End => count - 1,
        _ => cur_pos,
    }
}

// ---------------------------------------------------------------------------
// T6: Zoom step helper
// ---------------------------------------------------------------------------

/// Discrete zoom steps (percent expressed as multiplier). 0.0 = AUTO
/// (follow the system display scale) sits below the list: stepping down from
/// the smallest step wraps into AUTO.
const ZOOM_STEPS: &[f32] = &[0.6, 0.8, 1.0, 1.25, 1.5, 2.0];
const ZOOM_AUTO: f32 = 0.0;

/// Compute the next zoom level by stepping through [`ZOOM_STEPS`], with
/// [`ZOOM_AUTO`] (0.0) as the smallest setting.
///
/// `direction`: +1 = zoom in (larger), -1 = zoom out (smaller).
fn zoom_step(cur: f32, direction: i32) -> f32 {
    if direction == 0 {
        return cur;
    }
    if cur <= ZOOM_AUTO + 0.01 {
        // AUTO steps up into the first list entry; stepping down from AUTO
        // stays in AUTO.
        return if direction > 0 { ZOOM_STEPS[0] } else { ZOOM_AUTO };
    }
    let nearest = ZOOM_STEPS
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| {
            let da = (**a - cur).abs();
            let db = (**b - cur).abs();
            da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|(i, _)| i)
        .unwrap_or(0);
    let next = (nearest as isize + direction as isize) as usize;
    if next >= ZOOM_STEPS.len() {
        // Stepping up past the largest step wraps into AUTO (so AUTO is
        // always reachable).
        ZOOM_AUTO
    } else {
        ZOOM_STEPS[next]
    }
}

// ---------------------------------------------------------------------------
// T6: Param group label helper
// ---------------------------------------------------------------------------

/// Extract the group prefix from a parameter name by splitting on `_`.
///
/// `"global_makeup"` → `"global"`, `"threshold_knee"` → `"threshold"`,
/// `"gain"` → `"gain"`, `""` → `""`.
fn param_group_label(name: &str) -> &str {
    name.split('_').next().unwrap_or(name)
}

/// Active-module row marker: deep-green tint fill (state visible at a
/// glance). Painted before the selection pill so selected rows layer both.
fn p_state_fill(painter: &egui::Painter, rect: Rect, accent: Color32) {
    painter.rect_filled(rect, CornerRadius::same(8), theme::with_alpha(accent, 0.10));
}

/// Truncate a label with an ellipsis so it fits `max_w` pixels at the given
/// font (rack rows keep name + latency badge on one line).
fn truncate_to_width(
    painter: &egui::Painter,
    text: &str,
    font: egui::FontId,
    max_w: f32,
) -> String {
    const ELLIPSIS: char = '\u{2026}';
    if painter
        .layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE)
        .size()
        .x
        <= max_w
    {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    for keep in (0..chars.len()).rev() {
        let mut candidate: String = chars[..keep].iter().collect();
        candidate.push(ELLIPSIS);
        if painter
            .layout_no_wrap(candidate.clone(), font.clone(), Color32::WHITE)
            .size()
            .x
            <= max_w
        {
            return candidate;
        }
    }
    ELLIPSIS.to_string()
}

/// Convert a raw snake_case parameter/field name into human-readable
/// Title Case: "sine_level" -> "Sine Level", "pms_gain" -> "Pms Gain".
fn humanize_name(name: &str) -> String {
    name.split('_')
        .map(|w| {
            let mut c = w.chars();
            match c.next() {
                None => String::new(),
                Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Return the visual position (0-based index into `order`) of the module
/// identified by `module_idx`, or `None` if not found.
///
/// `order` is a permutation of module indices. This is the inverse of
/// `order[position] == module_idx` → `position`.
pub fn position_of_module(order: &[usize], module_idx: usize) -> Option<usize> {
    order.iter().position(|&m| m == module_idx)
}

// ---------------------------------------------------------------------------
// Editor state
// ---------------------------------------------------------------------------

pub struct EditorState {
    pub params: Arc<AkiFxParams>,
    pub entries: Vec<ModuleUiEntry>,
    /// Shared with the audio thread's ModuleChain — read to render rows in
    /// processing order; write on drag commit.
    pub order: SharedOrder,
    /// Module index (0..entries.len()), NOT position in visual order.
    /// The accent bar follows the module wherever it moves after reorder.
    pub selected: usize,
    /// Output peak meters shared with the audio thread (absolute value).
    pub peak_l: Arc<AtomicF32>,
    pub peak_r: Arc<AtomicF32>,
    /// Live spectrum handle from the Spectral Compressor module, when
    /// present (set by `Plugin::editor()`).
    pub spectrum_view: Option<crate::modules::spectral_compressor::analyzer::SpectrumView>,
    /// Cached grain-noise texture for the aurora background (lazily built on
    /// the first painted frame).
    pub noise: Option<egui::TextureHandle>,
    /// Peak-meter display state: shown values decay smoothly in the GUI
    /// (fast attack from the atomics, slow release).
    pub meter_db_l: f32,
    pub meter_db_r: f32,
    /// Latched overload indicator — stays red until the meter is clicked.
    pub clip_latched: bool,
    /// Last applied factory preset (index into `presets::PRESETS`).
    pub active_preset: Option<usize>,
}

// ---------------------------------------------------------------------------
// Drag state — stored in egui frame memory across frames
// ---------------------------------------------------------------------------

#[derive(Clone, Default)]
struct DragState {
    active: bool,
    /// Visual position the item is being dragged *from*.
    source_pos: usize,
    /// Visual position the item would be inserted *at*.
    target_pos: usize,
}

fn drag_id() -> egui::Id {
    egui::Id::new("akifx_rack_drag")
}
fn about_id() -> egui::Id {
    egui::Id::new("akifx_show_about")
}

// ---------------------------------------------------------------------------
// Editor creation — called from Plugin::editor()
// ---------------------------------------------------------------------------

pub fn create_editor(
    params: Arc<AkiFxParams>,
    entries: Vec<ModuleUiEntry>,
    order: SharedOrder,
    peak_l: Arc<AtomicF32>,
    peak_r: Arc<AtomicF32>,
    spectrum_view: Option<crate::modules::spectral_compressor::analyzer::SpectrumView>,
) -> Option<Box<dyn Editor>> {
    let egui_state = EguiState::from_size(default_window_size().0, default_window_size().1);
    // Clone the Arc so the update closure can drive the resize corner.
    let egui_state_for_resize = egui_state.clone();

    create_egui_editor(
        egui_state,
        EditorState {
            params,
            entries,
            order,
            selected: 0,
            peak_l,
            peak_r,
            spectrum_view,
            noise: None,
            meter_db_l: METER_MIN_DB,
            meter_db_r: METER_MIN_DB,
            clip_latched: false,
            active_preset: None,
        },
        // build: called once when the editor window is created
        |ctx, _user_state| {
            theme::load_fonts(ctx);
            theme::configure_visuals(ctx);
            // Seed the star bloom so it plays once on editor open.
            ctx.memory_mut(|m| {
                m.data
                    .insert_temp(egui::Id::new("akifx_star_bloom"), 0.0_f32)
            });
        },
        // update: called every frame
        move |ctx, setter, user_state| {
            // Font zoom — sync theme zoom from the persisted param.
            // (ctx.set_pixels_per_point is IGNORED by the baseview renderer,
            // which always presents at the system scale factor; scaling is
            // therefore implemented at the theme font-size level instead.)
            let z = *user_state.params.ui_zoom.lock();
            // 0.0 = AUTO: follow the system display scale (baseview does not
            // apply DPI scaling to the egui renderer on Windows).
            let effective = if z <= 0.01 { theme::system_scale_factor() } else { z };
            let z_pct = (effective * 100.0).round() as u32;
            if theme::font_zoom_pct() != z_pct {
                theme::set_font_zoom_pct(z_pct);
                theme::apply_text_styles(ctx);
            }

            ResizableWindow::new("akifx_resize")
                .min_size(Vec2::new(
                    MIN_SIZE.0 * theme::system_scale_factor(),
                    MIN_SIZE.1 * theme::system_scale_factor(),
                ))
                .show(ctx, egui_state_for_resize.as_ref(), |ui| {
                    render_editor(ui, setter, user_state);
                });
        },
    )
}

// ---------------------------------------------------------------------------
// Top-level editor layout
// ---------------------------------------------------------------------------

fn render_editor(ui: &mut egui::Ui, setter: &ParamSetter, state: &mut EditorState) {
    // Aurora curtain + grain behind everything; all fills above stay
    // transparent so the background breathes through the glass cards.
    paint::background(ui, &mut state.noise);

    // CRITICAL: use the CLIP RECT for sizing, not available_height(). Inside
    // ResizableWindow's child ui, available_height() can be unbounded, which
    // previously inflated the middle panel so much that the bottom master
    // strip was pushed entirely out of the visible window (user complaint:
    // "界面总是显示不全").
    let total_width = ui.clip_rect().width();
    let total_height = ui.clip_rect().height();
    // Every layout dimension below scales with the current UI zoom so type
    // and geometry stay in proportion (at 100% all factors are 1.0 and the
    // layout is unchanged).
    let s = ui_scale();
    let top_bar_h = sc(TOP_BAR_HEIGHT);
    let footer_h = sc(FOOTER_HEIGHT);
    let gap = sc(CARD_GAP);
    #[cfg(test)]
    {
        let mut g = test_probe::GEOMETRY.lock();
        g.total_size = Vec2::new(total_width, total_height);
        g.about_visible = false;
    }

    // ── Title bar (frosted strip) ─────────────────────────────────────────
    let (title_rect, _) =
        ui.allocate_exact_size(Vec2::new(total_width, top_bar_h), egui::Sense::hover());
    #[cfg(test)]
    { test_probe::GEOMETRY.lock().title_rect = title_rect; }
    paint::frosted_strip(ui.painter(), title_rect);
    ui.allocate_new_ui(
            egui::UiBuilder::new()
                .max_rect(title_rect)
                .layout(egui::Layout::top_down(egui::Align::LEFT)),
            |ui| {
        render_title_bar(ui, setter, state);
    });
    ui.add_space(gap);

    // ── Middle: rack card + module card ───────────────────────────────────
    let rack_w = rack_width(
        total_width,
        s,
        longest_module_name_width(ui, state),
        max_badge_width(ui, state),
    );
    // Deterministic fit: title + (auto item spacing) + gap + middle +
    // (auto item spacing) + gap + footer = total_height exactly, so the
    // footer is never clipped at the bottom of the window. egui advances the
    // layout cursor by `item_spacing.y` after each allocated rect.
    let auto_spacing = ui.spacing().item_spacing.y;
    let middle_height =
        (total_height - top_bar_h - footer_h - 2.0 * (gap + auto_spacing)).max(120.0);
    let param_width = (total_width - rack_w - 12.0 * s).max(380.0 * s);
    ui.allocate_ui_with_layout(
        Vec2::new(total_width, middle_height),
        egui::Layout::left_to_right(egui::Align::TOP),
        |ui| {
            // Rack navigation card
            let (rack_rect, _) =
                ui.allocate_exact_size(Vec2::new(rack_w, middle_height), egui::Sense::hover());
            let rack_content = paint::glass_card(ui.painter(), rack_rect);
            let rack_content_h = rack_content.height();
            ui.allocate_new_ui(
                egui::UiBuilder::new()
                    .max_rect(rack_content)
                    .id_salt("akifx_rack_card")
                    .layout(egui::Layout::top_down(egui::Align::LEFT)),
                |ui| {
                    render_rack_panel(ui, state, rack_w, rack_content_h);
                },
            );

            ui.add_space(12.0 * s);

            // Module card (fills the remainder)
            let card_left = rack_rect.right() + 12.0 * s;
            let card_rect = Rect::from_min_size(
                Pos2::new(card_left, rack_rect.top()),
                Vec2::new(param_width, middle_height),
            );
            let card_content = paint::glass_card(ui.painter(), card_rect);
            ui.allocate_new_ui(
                egui::UiBuilder::new()
                    .max_rect(card_content)
                    .id_salt("akifx_param_card")
                    .layout(egui::Layout::top_down(egui::Align::LEFT)),
                |ui| {
                    render_param_panel(ui, setter, state);
                },
            );
        },
    );
    ui.add_space(gap);

    // ── Footer (frosted strip) ────────────────────────────────────────────
    let (footer_rect, _) =
        ui.allocate_exact_size(Vec2::new(total_width, footer_h), egui::Sense::hover());
    #[cfg(test)]
    { test_probe::GEOMETRY.lock().footer_rect = footer_rect; }
    paint::frosted_strip(ui.painter(), footer_rect);
    ui.allocate_new_ui(
            egui::UiBuilder::new()
                .max_rect(footer_rect)
                .layout(egui::Layout::top_down(egui::Align::LEFT)),
            |ui| {
        render_footer(ui, setter, state);
    });

    // ── About floating window (rendered last, on top) ────────────────────
    let show_about = ui.memory(|m| m.data.get_temp::<bool>(about_id()).unwrap_or(false));
    if show_about {
        let mut still_open = true;
        let mut close_clicked = false;
        let p = pal();
        // Opaque surface so the rack/title-bar text behind never bleeds
        // through; anchored to the center of the editor.
        let about_bg = theme::mix(p.surface_1, Color32::WHITE, 0.6);
        #[cfg_attr(not(test), allow(unused_variables))]
        let about_resp = egui::Window::new("About AkiFX")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .default_width(sc(460.0))
            .open(&mut still_open)
            .frame(
                egui::Frame::NONE
                    .fill(about_bg)
                    .stroke(Stroke::new(1.0, p.border))
                    .inner_margin(sc(16.0))
                    .corner_radius(CornerRadius::same(theme::radius::MD as u8))
                    .shadow(theme::card_shadow()),
            )
            .show(ui.ctx(), |ui| {
                #[cfg(test)]
                { test_probe::GEOMETRY.lock().about_visible = true; }
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new(format!("AkiFX v{}", env!("CARGO_PKG_VERSION")))
                            .font(theme::heading(17.0))
                            .color(p.text_primary)
                            .strong(),
                    );
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(
                            "Integrates plugins inspired by Andrew Reeman's \
                             SpectralSuite (Unlicense) and Robbert van der Helm's \
                             NIH-plug plugins (ISC/GPLv3).",
                        )
                        .font(theme::body(12.5))
                        .color(p.text_secondary),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(
                            "Airwindows Hard Vacuum port credit: Chris Johnson.",
                        )
                        .font(theme::body(12.5))
                        .color(p.text_secondary),
                    );
                    // Signature quote line (one per app)
                    ui.add_space(10.0);
                    paint::hairline(ui.painter(), Rect::from_min_max(
                        Pos2::new(ui.cursor().left(), ui.cursor().top()),
                        Pos2::new(ui.cursor().right(), ui.cursor().top() + 1.0),
                    ));
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new("\u{201c}The space between notes is where \
                            the story lives.\u{201d}")
                            .font(theme::display_italic(13.0))
                            .color(p.text_tertiary),
                    );
                    ui.add_space(10.0);
                    ui.vertical_centered(|ui| {
                        let close_btn = ui.add(
                            egui::Button::new(
                                RichText::new("Close").font(theme::sans_medium(14.0)).color(p.text_primary),
                            )
                            .fill(theme::with_alpha(p.accent, 0.10))
                            .stroke(Stroke::new(1.0, p.accent))
                            .min_size(Vec2::new(sc(96.0), sc(30.0))),
                        );
                        #[cfg(test)]
                        { test_probe::GEOMETRY.lock().about_close_rect = close_btn.rect; }
                        if close_btn.clicked() {
                            close_clicked = true;
                        }
                    });
                });
            });
        #[cfg(test)]
        { test_probe::GEOMETRY.lock().about_rect = about_resp.map(|r| r.response.rect).unwrap_or(Rect::NOTHING); }
        // `Window::open(&mut)` clears `still_open` on its title-bar X; the
        // in-window Close button sets `close_clicked`. Either way persist
        // "closed" so the About button re-opens it on the next click.
        if close_clicked {
            still_open = false;
        }
        if !still_open {
            ui.memory_mut(|m| m.data.insert_temp(about_id(), false));
        }
    }
}

/// Width of the longest module display name at the current zoom.
fn longest_module_name_width(ui: &egui::Ui, state: &EditorState) -> f32 {
    let font = theme::sans_semibold(15.0);
    state
        .entries
        .iter()
        .map(|e| {
            ui.painter()
                .layout_no_wrap(e.name.to_owned(), font.clone(), Color32::WHITE)
                .size()
                .x
        })
        .fold(0.0, f32::max)
}

/// Width of the widest latency badge currently shown (equivalently the
/// longest possible badge when every entry reports a value), at the current
/// zoom. Used to size the rack so the longest module name always fits next to
/// its badge.
fn max_badge_width(ui: &egui::Ui, state: &EditorState) -> f32 {
    let widest_text = state
        .entries
        .iter()
        .filter(|e| e.latency_samples() > 0)
        .map(|e| format!("{} smp", e.latency_samples()))
        .max_by_key(|t| t.len())
        .unwrap_or_else(|| MAX_BADGE_TEXT.to_owned());
    let width = ui
        .painter()
        .layout_no_wrap(widest_text, theme::mono(11.0), Color32::WHITE)
        .size()
        .x;
    // Cap at the generic "NNNNN smp" width so the rack does not jitter if a
    // module's latency grows to an unusual number of digits.
    let generic = ui
        .painter()
        .layout_no_wrap(MAX_BADGE_TEXT.to_owned(), theme::mono(11.0), Color32::WHITE)
        .size()
        .x;
    width.min(generic)
}

// ---------------------------------------------------------------------------
// Preset application (factory presets, title-bar PresetBar)
// ---------------------------------------------------------------------------

/// Bridges [`presets::PatchSink`] to the editor state and the host-notifying
/// [`ParamSetter`]: module enable flags write straight into the shared bypass
/// atomics, parameter values go through begin/set/end gesture groups.
struct GuiPresetSink<'a> {
    entries: &'a [ModuleUiEntry],
    setter: &'a ParamSetter<'a>,
}

impl crate::presets::PatchSink for GuiPresetSink<'_> {
    fn set_module_enabled(&mut self, module: usize, enabled: bool) {
        if let Some(entry) = self.entries.get(module) {
            entry.bypass.store(!enabled, Ordering::Relaxed);
        }
    }

    unsafe fn set_normalized(&mut self, _module: usize, _id: &str, ptr: &ParamPtr, normalized: f32) {
        match ptr {
            ParamPtr::FloatParam(p) => {
                self.setter.begin_set_parameter(&**p);
                self.setter.set_parameter_normalized(&**p, normalized);
                self.setter.end_set_parameter(&**p);
            }
            ParamPtr::IntParam(p) => {
                self.setter.begin_set_parameter(&**p);
                self.setter.set_parameter_normalized(&**p, normalized);
                self.setter.end_set_parameter(&**p);
            }
            ParamPtr::BoolParam(p) => {
                self.setter.begin_set_parameter(&**p);
                self.setter.set_parameter_normalized(&**p, normalized);
                self.setter.end_set_parameter(&**p);
            }
            ParamPtr::EnumParam(p) => {
                self.setter.begin_set_parameter(&**p);
                self.setter.set_parameter_normalized(&**p, normalized);
                self.setter.end_set_parameter(&**p);
            }
        }
    }
}

/// Apply a factory preset through the host-notifying sink and mirror the new
/// module power states into the persisted `module_enabled` params.
fn apply_preset(state: &mut EditorState, setter: &ParamSetter, index: usize) {
    let Some(preset) = crate::presets::PRESETS.get(index) else {
        return;
    };
    let mut sink = GuiPresetSink {
        entries: &state.entries,
        setter,
    };
    crate::presets::apply_to_sink(preset, state.params.as_ref(), &mut sink);
    crate::gui::state::sync_persisted_enabled(state.params.as_ref(), &state.entries);
    state.active_preset = Some(index);
}

// ---------------------------------------------------------------------------
// Title bar
// ---------------------------------------------------------------------------

/// Measure a single-line string with the given font at the current zoom.
fn text_width(ui: &egui::Ui, text: &str, font: egui::FontId) -> f32 {
    ui.painter()
        .layout_no_wrap(text.to_owned(), font, Color32::WHITE)
        .size()
        .x
}

fn render_title_bar(ui: &mut egui::Ui, setter: &ParamSetter, state: &mut EditorState) {
    let p = pal();
    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.add_space(sc(theme::space::S4));

        // Signature star with bloom-in animation (seeded at editor open)
        let star_size = sc(18.0);
        let (star_rect, _) =
            ui.allocate_exact_size(Vec2::new(star_size, star_size), egui::Sense::hover());
        let bloom = ui
            .ctx()
            .animate_value_with_time(egui::Id::new("akifx_star_bloom"), 1.0_f32, 0.45);
        paint::star(
            ui.painter(),
            star_rect.center(),
            star_size,
            p.grad_c,
            bloom,
            0.0,
        );
        if bloom < 0.999 {
            ui.ctx().request_repaint();
        }

        ui.add_space(sc(2.0));

        // AkiFX wordmark (Fraunces SemiBold)
        ui.label(
            RichText::new("AkiFX")
                .font(theme::heading(25.0))
                .color(p.text_primary)
                .strong(),
        );

        // Eyebrow subtitle (decorative) — dropped when the right cluster or
        // the PresetBar slot would otherwise be clipped at large zoom factors.
        let subtitle = "SpectralSuite \u{00d7} NIH-plug suite";
        let subtitle_w = text_width(
            ui,
            &theme::eyebrow_text(subtitle),
            theme::sans_semibold(11.0),
        ) + sc(6.0);
        let left_w = sc(theme::space::S4) + star_size + sc(2.0)
            + text_width(ui, "AkiFX", theme::heading(25.0))
            + subtitle_w;

        // Right cluster: live total PDC badge + PresetBar slot.
        let total_latency: u64 = state::total_latency_samples(&state.entries);
        let pdc_text = format!("PDC {} smp", total_latency);
        let pdc_w = text_width(ui, &pdc_text, theme::mono(12.5));
        let presets = crate::presets::PRESETS;
        let natural_slot_w = sc(236.0);
        let right_min = sc(theme::space::S4) + pdc_w + sc(theme::space::S3)
            + (if presets.is_empty() { natural_slot_w } else { sc(236.0) });
        // `available_width` here is the whole title bar minus the left cursor.
        let avail = ui.available_width() + sc(theme::space::S4) + star_size + sc(2.0)
            + text_width(ui, "AkiFX", theme::heading(25.0));
        let show_subtitle = left_w + right_min <= avail;
        if show_subtitle {
            ui.add_space(sc(6.0));
            ui.label(theme::eyebrow(subtitle));
        }
        let used_left = if show_subtitle {
            left_w
        } else {
            left_w - subtitle_w
        };
        // Slot width fits whatever remains when zoom makes everything too wide.
        let remaining_slot =
            (avail - used_left - sc(theme::space::S4) - pdc_w - sc(theme::space::S3)).max(sc(56.0));
        let slot_w = natural_slot_w.min(remaining_slot);

        #[cfg(test)]
        { test_probe::GEOMETRY.lock().pdc_text = pdc_text.clone(); }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(sc(theme::space::S4));
            ui.label(
                RichText::new(pdc_text)
                    .font(theme::mono(12.5))
                    .color(p.text_secondary),
            )
            .on_hover_text(
                "Total processing latency contributed by enabled effects (samples).",
            );

            ui.add_space(sc(theme::space::S3));

            // PresetBar: previous · name dropdown · next. Ships empty — the
            // controls gray out until the table has entries.
            if presets.is_empty() {
                let (slot_rect, _) = ui.allocate_exact_size(
                    Vec2::new(slot_w, sc(28.0)),
                    egui::Sense::hover(),
                );
                let painter = ui.painter_at(slot_rect);
                painter.rect_filled(
                    slot_rect,
                    theme::radius::SM,
                    theme::with_alpha(p.text_primary, 0.04),
                );
                painter.rect_stroke(
                    slot_rect,
                    theme::radius::SM,
                    Stroke::new(1.0, theme::with_alpha(p.border, 0.7)),
                    egui::StrokeKind::Inside,
                );
                let preset_label =
                    if slot_w >= text_width(ui, "Preset", theme::sans_medium(13.0)) + sc(16.0) {
                        "Preset"
                    } else {
                        ""
                    };
                painter.text(
                    slot_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    preset_label,
                    theme::sans_medium(13.0),
                    p.text_tertiary,
                );
                ui.allocate_rect(slot_rect, egui::Sense::hover())
                    .on_hover_text("Factory presets \u{2014} reserved");
            } else {
            let current = state.active_preset;
            let step = |delta: i32, ui: &mut egui::Ui, state: &mut EditorState, setter: &ParamSetter| {
                let preset_count = crate::presets::PRESETS.len();
                let current = state.active_preset;
                let next = match current {
                    Some(i) => (i as i32 + delta).rem_euclid(preset_count as i32) as usize,
                    None if delta > 0 => 1.min(preset_count - 1),
                    None => 0,
                };
                apply_preset(state, setter, next);
                ui.ctx().request_repaint();
            };
            // right_to_left lays the first-added widget out at the right:
            // this is the NEXT stepper (›) as seen on screen.
            let next_btn = ui.add(
                egui::Button::new(
                    RichText::new("\u{203a}").font(theme::sans_semibold(17.0)).color(p.text_secondary),
                )
                .fill(Color32::TRANSPARENT)
                .min_size(Vec2::new(sc(28.0), sc(28.0))),
            );
            if next_btn.on_hover_text("Next preset").clicked() {
                step(1, ui, state, setter);
            }

            let selected_name = current
                .and_then(|i| crate::presets::PRESETS.get(i))
                .map(|pr| pr.name)
                .unwrap_or("Preset");
            egui::ComboBox::from_id_salt("akifx_preset_bar")
                .width((slot_w - sc(2.0 * 28.0)).max(sc(80.0)))
                .selected_text(selected_name)
                .show_ui(ui, |ui| {
                    for (i, pr) in presets.iter().enumerate() {
                        let label = if pr.reset_all {
                            pr.name.to_owned()
                        } else {
                            format!("{} \u{2014} {}", pr.name, pr.role)
                        };
                        if ui.selectable_label(current == Some(i), label).clicked() {
                            apply_preset(state, setter, i);
                            ui.ctx().request_repaint();
                        }
                    }
                })
                .response
                .on_hover_text("Factory presets \u{2014} light to heavy; never touches master gain, the limiter, or global bypass");

            // second-added = leftmost on screen: the PREVIOUS stepper (‹).
            let prev_btn = ui.add(
                egui::Button::new(
                    RichText::new("\u{2039}").font(theme::sans_semibold(17.0)).color(p.text_secondary),
                )
                .fill(Color32::TRANSPARENT)
                .min_size(Vec2::new(sc(28.0), sc(28.0))),
            );
            if prev_btn.on_hover_text("Previous preset").clicked() {
                step(-1, ui, state, setter);
            }
            }
        });
    });
}

fn render_rack_panel(
    ui: &mut egui::Ui,
    state: &mut EditorState,
    rack_w: f32,
    #[allow(unused_variables)] card_content_h: f32,
) {
    let p = pal();
    let s = ui_scale();
    ui.add_space(sc(8.0));
    ui.label(theme::eyebrow("Effect Rack"));
    ui.add_space(sc(4.0));

    // Rows divide the space left below the header evenly so all 11 modules
    // fit without scrolling at 100% zoom and at the minimum window size.
    // Each row is followed by egui's item_spacing.y (3·s) plus a 2·s gap, so
    // the stride is row_h + 5·s. Only when that row height would drop below
    // the readable floor (very small window at high zoom) does the list fall
    // back to scrolling with a visible scrollbar instead of clipping rows.
    let count = crate::MODULE_COUNT as f32;
    let gap_after_row = theme::scaled(3.0) + sc(2.0);
    // Leave slack for per-row pixel rounding (~0.5pt per row) plus 1pt so the
    // 11 rows always stay inside the viewport when the fit branch is taken.
    let region_h = (ui.available_height() - 1.0 * s - 0.5 * s * count).max(0.0);
    let min_row_h = 24.0 * s;
    let max_row_h = 64.0 * s;
    let fit_row_h = region_h / count - gap_after_row;
    let (row_h, scrollable) = if fit_row_h < min_row_h {
        (min_row_h, true)
    } else {
        (fit_row_h.min(max_row_h), false)
    };

    // Snapshot order once per frame (clone under lock, drop lock immediately).
    let order_snapshot = state.order.lock().clone();

    // Read drag state from egui memory.
    let drag = ui.memory(|m| {
        m.data
            .get_temp::<DragState>(drag_id())
            .unwrap_or_default()
    });

    // Compute visual order — if dragging, move the dragged item to the target.
    let visual_order = if drag.active && drag.source_pos < order_snapshot.len() {
        let mut vo = order_snapshot.clone();
        let item = vo.remove(drag.source_pos);
        let target = drag.target_pos.min(vo.len());
        vo.insert(target, item);
        vo
    } else {
        order_snapshot.clone()
    };

    // Mutable drag state updated during row rendering.
    let mut new_drag = drag.clone();
    let mut new_selected = state.selected;
    let mut row_rects: Vec<Rect> = Vec::with_capacity(21);
    #[cfg(test)]
    let mut row_names: Vec<String> = Vec::with_capacity(21);
    #[cfg(test)]
    let mut badge_texts: Vec<String> = Vec::with_capacity(21);
    #[cfg(test)]
    let mut focused_row: Option<usize> = None;

    // Drop pulse animation — fades the landed row from lifted to normal.
    let pulse_id = egui::Id::new("akifx_drop_pulse");
    let pulse: f32 = ui.ctx().animate_value_with_time(pulse_id, 1.0, 0.2);

    // T4: Set grabbing cursor once per frame while drag is active.
    if drag.active {
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
    }

    // T4: Capture rack viewport rect BEFORE ScrollArea::show() closes over ui.
    // For drag-edge autoscroll hit-testing.
    let rack_viewport_before = ui.available_rect_before_wrap();

    // ── T3/T5: Keyboard nav + drop-scroll — compute BEFORE show() ────
    // Keys only processed when no text field has focus (no text inputs exist
    // in the rack panel, so always-on is correct and simpler).
    let mut pending_scroll_to_pos: Option<usize> = None;
    if !drag.active {
        let cur_pos =
            position_of_module(&order_snapshot, state.selected).unwrap_or(0);
        let count = visual_order.len();
        let new_pos = ui.input(|i| {
            for key in [
                egui::Key::ArrowUp,
                egui::Key::ArrowDown,
                egui::Key::PageUp,
                egui::Key::PageDown,
                egui::Key::Home,
                egui::Key::End,
            ] {
                if i.key_pressed(key) {
                    return next_rack_position(cur_pos, count, key);
                }
            }
            cur_pos // no key pressed → same position
        });
        if new_pos != cur_pos && new_pos < visual_order.len() {
            new_selected = visual_order[new_pos];
            pending_scroll_to_pos = Some(new_pos);
        }
    }
    // T5: scroll to drop target after drag release — ONE-SHOT only.
    // (source==target equality marks the drag as consumed; otherwise this
    // would re-trigger every frame and lock scrolling to the landing spot.)
    if !drag.active && drag.source_pos != drag.target_pos {
        let landed_pos = new_drag.target_pos.min(visual_order.len().saturating_sub(1));
        pending_scroll_to_pos = Some(landed_pos);
        // Consume: mark drag as fully handled.
        new_drag.source_pos = new_drag.target_pos;
    }

    // Visible scroll bar only matters when the rows do not fit at the current
    // window height / zoom. The rows normally fit exactly, so no bar appears.
    let scroll_visibility = if scrollable {
        egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded
    } else {
        egui::scroll_area::ScrollBarVisibility::AlwaysHidden
    };

    let scroll_out = egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .id_salt("akifx_rack_scroll")
        .scroll_bar_visibility(scroll_visibility)
        .show(ui, |ui| {
            // ── T4: Drag-edge auto-scroll (MUST run on the ScrollArea's own
            // child ui — calling scroll_with_delta on the outer ui has no
            // effect on this viewport, QA-proven) ─────────────────────────
            if new_drag.active {
                let edge_zone = 34.0 * s;
                let max_speed = 14.0 * s;
                let clip = ui.clip_rect();
                if let Some(ptr) = ui.ctx().input(|i| i.pointer.hover_pos()) {
                    let dir = if ptr.y < clip.top() + edge_zone {
                        let t = ((clip.top() + edge_zone - ptr.y) / edge_zone).clamp(0.0, 1.0);
                        Some(-t * max_speed)
                    } else if ptr.y > clip.bottom() - edge_zone {
                        let t = ((ptr.y - (clip.bottom() - edge_zone)) / edge_zone).clamp(0.0, 1.0);
                        Some(t * max_speed)
                    } else {
                        None
                    };
                    if let Some(dy) = dir.filter(|d| d.abs() > 0.05) {
                        ui.scroll_with_delta(egui::Vec2::new(0.0, dy));
                        ui.ctx().request_repaint();
                    }
                }
            }
            let inner_w = rack_w - 48.0 * s;
            for (pos, &module_idx) in visual_order.iter().enumerate() {
                if module_idx >= state.entries.len() {
                    continue;
                }
                let entry = &state.entries[module_idx];
                let is_selected = module_idx == state.selected && !drag.active;
                let is_bypassed = entry.bypass.load(Ordering::Relaxed);
                let is_being_lifted = drag.active && drag.source_pos == pos;
                let is_active = !is_bypassed;

                // ── T4: Hover background (before content, lowest z) ──────
                let hover_bg = theme::with_alpha(p.text_primary, 0.06);

                // ── Row passive rect (NO senses!) ────────────────────────
                // CRITICAL FIX 2: even Sense::hover() registers this rect as
                // an interactable and can steal hover/click candidacy from
                // child widgets (QA-proven). Fully passive; hover state now
                // derives from sel_rect response instead.
                let row_rect = Rect::from_min_size(
                    ui.cursor().min,
                    Vec2::new(ui.available_width().min(inner_w), row_h),
                );
                // Advance layout past the row WITHOUT registering any
                // interactable (Sense::hover()/click() on this full-row rect
                // steals hit-testing from child widgets — QA-proven).
                ui.advance_cursor_after_rect(row_rect);

                // ── T3/T5: Scroll into view for keyboard/drop target ─────
                if pending_scroll_to_pos == Some(pos) {
                    ui.scroll_to_rect(row_rect, Some(egui::Align::Center));
                    pending_scroll_to_pos = None; // consume once
                }

                // Active-module state marker: a deep-green tinted fill over
                // the whole row (the LED alone was too subtle).
                if is_active {
                    p_state_fill(ui.painter(), row_rect, pal().accent);
                }

                // ── Selected pill: accent 13% fill + neon edge on top ────
                {
                    let p = ui.painter();
                    if is_selected {
                        p.rect_filled(
                            row_rect,
                            CornerRadius::same(theme::radius::SM as u8),
                            theme::with_alpha(pal().accent, 0.13),
                        );
                        paint::neon_edge(p, row_rect);
                    }

                    // Lift background — same layer, painted BEFORE the row
                    // content so the text stays visible while dragging (an
                    // earlier Foreground-layer fill covered it, leaving a
                    // blank patch).
                    if is_being_lifted {
                        p.rect_filled(
                            row_rect,
                            CornerRadius::same(8),
                            theme::mix(pal().surface_2, pal().bg_base, 0.25),
                        );
                        p.rect_stroke(
                            row_rect,
                            CornerRadius::same(8),
                            Stroke::new(1.5, pal().accent),
                            StrokeKind::Outside,
                        );
                    }

                    // Drop pulse — after release the landed row's highlight
                    // fades out (starts below full opacity so it reads as a
                    // soft landing, not a patch).
                    if !drag.active && pulse < 0.99 {
                        let lift_factor = (1.0 - pulse).clamp(0.0, 1.0) * 0.6;
                        p.rect_filled(
                            row_rect,
                            CornerRadius::same(8),
                            theme::with_alpha(pal().surface_2, lift_factor),
                        );
                    }
                } // drop painter borrow

                // ── Row content — parent-scope zones (no child-UI!) ────
                // T1: LED click zone (left 34 px at 100% zoom)
                let led_zone = Rect::from_min_size(
                    row_rect.min,
                    Vec2::new(sc(34.0), row_h),
                );
                let led_resp = ui.allocate_rect(led_zone, egui::Sense::click())
                    .on_hover_cursor(CursorIcon::PointingHand);

                // T1: Grip drag zone (34..72 px at 100% zoom)
                let grip_zone = Rect::from_min_size(
                    Pos2::new(row_rect.left() + sc(34.0), row_rect.top()),
                    Vec2::new(sc(38.0), row_h),
                );
                // Sense clicks as well as drags: a plain press without moving
                // past the drag threshold is a click (selects the row, never
                // reorders).
                let grip_resp = ui.allocate_rect(grip_zone, egui::Sense::click_and_drag())
                    .on_hover_cursor(CursorIcon::Grab);

                // T1: Selection strip (72 px..right-8) — also drives is_hovered
                let sel_zone = Rect::from_min_size(
                    Pos2::new(row_rect.left() + sc(72.0), row_rect.top()),
                    Vec2::new((rack_w - 48.0 * s - sc(72.0) - sc(8.0)).max(40.0 * s), row_h),
                );
                let sel_resp_zone = ui.allocate_rect(sel_zone, egui::Sense::click());
                let is_hovered = !drag.active && !is_selected && sel_resp_zone.hovered();

                // T11: A grip press only becomes a reorder drag once the
                // pointer has moved past the threshold. The press origin is
                // recorded while the button is down and compared against
                // the current pointer; below the threshold the gesture is a
                // plain click (selection/focus, order untouched).
                let pointer_pos = ui.input(|i| i.pointer.hover_pos());
                let press_origin = ui.input(|i| i.pointer.press_origin());
                let grip_pressed = grip_resp.is_pointer_button_down_on();
                let held_since = if grip_pressed {
                    press_origin
                } else {
                    None
                };
                if grip_resp.drag_started() {
                    // Record the intended source; activation waits for threshold.
                    ui.memory_mut(|m| {
                        m.data.insert_temp(rack_press_id(), DragState {
                            active: false,
                            source_pos: pos,
                            target_pos: pos,
                        })
                    });
                }
                let press = ui.memory(|m| m.data.get_temp::<DragState>(rack_press_id()));
                let moved = match (held_since.or(press.as_ref().and(press_origin)), pointer_pos) {
                    (Some(o), Some(pt)) => (pt - o).length() >= RACK_DRAG_THRESHOLD * s,
                    _ => false,
                };
                if !new_drag.active && grip_pressed && moved {
                    if let Some(pr) = press {
                        new_drag.active = true;
                        new_drag.source_pos = pr.source_pos;
                        new_drag.target_pos = pr.source_pos;
                    }
                }
                if !grip_pressed && !grip_resp.dragged() {
                    // Button released (or never on the grip): drop the
                    // pending press so a later hover cannot activate a drag.
                    if ui.memory(|m| m.data.get_temp::<DragState>(rack_press_id()).is_some()) {
                        ui.memory_mut(|m| m.data.remove::<DragState>(rack_press_id()));
                    }
                }

                // Selection click — from the selection strip, or from a grip
                // click that never passed the drag threshold. Focused
                // LED/sel/grip widgets also fire clicked() on Enter/Space
                // (egui's built-in keyboard activation), so the same path
                // covers keyboard selection and LED toggling.
                let grip_clicked = grip_resp.clicked();
                if (sel_resp_zone.clicked() || grip_clicked) && !drag.active && !new_drag.active {
                    new_selected = module_idx;
                }

                // LED toggle — click (or Enter/Space while focused) to
                // bypass/enable.
                if led_resp.clicked() && !drag.active {
                    entry.bypass.store(is_active, Ordering::Relaxed);
                    // Persist the new state so the host saves it.
                    crate::gui::state::sync_persisted_enabled(state.params.as_ref(), &state.entries);
                }

                // Row tooltip: full module name + description (also covers the
                // truncated-name case at narrow widths).
                let row_tip = format!(
                    "{}\n{}",
                    entry.name,
                    descriptions::module_intro(entry.id_prefix).unwrap_or("")
                );

                // LED tooltip (multiline: state + description)
                let led_tip = format!(
                    "Enable / disable \u{2014} disabled effects use zero CPU\n{}",
                    descriptions::module_intro(entry.id_prefix).unwrap_or("")
                );
                let led_resp = led_resp.on_hover_text(&led_tip);
                let grip_resp = grip_resp.on_hover_text(&row_tip);
                let sel_resp_zone = sel_resp_zone.on_hover_text(&row_tip);
                let row_has_focus = led_resp.has_focus() || grip_resp.has_focus() || sel_resp_zone.has_focus();
                #[cfg(test)]
                if row_has_focus {
                    focused_row = Some(pos);
                }

                // ── Paint content (after all rects allocated) ─────────
                {
                    let p = ui.painter();

                    // Hover bg — only for the clickable sel_zone area
                    if is_hovered && !is_being_lifted {
                        p.rect_filled(sel_zone, CornerRadius::same(8), hover_bg);
                    }

                    // Keyboard focus ring around the whole row (any of the
                    // row's focusable zones showing keyboard focus).
                    if row_has_focus {
                        theme::focus_ring(p, row_rect, CornerRadius::same(theme::radius::SM as u8));
                    }
                    if grip_resp.has_focus() {
                        p.rect_stroke(
                            grip_zone.shrink2(Vec2::new(2.0 * s, 1.0)),
                            CornerRadius::same(theme::radius::SM as u8),
                            Stroke::new(2.0, pal().accent),
                            StrokeKind::Inside,
                        );
                    }

                    // Draw LED circle at zone center
                    let led_center = Pos2::new(led_zone.left() + sc(15.0), led_zone.center().y);
                    if is_active {
                        p.circle_filled(led_center, sc(5.0), pal().accent);
                        p.circle_stroke(
                            led_center,
                            sc(8.0),
                            Stroke::new(2.0, theme::with_alpha(pal().accent, 0.6)),
                        );
                    } else {
                        p.circle_filled(led_center, sc(5.0), pal().border);
                        p.circle_stroke(
                            led_center,
                            sc(5.0),
                            Stroke::new(1.5, pal().border),
                        );
                    }
                    if led_resp.has_focus() {
                        p.circle_stroke(
                            led_center,
                            sc(10.5),
                            Stroke::new(2.0, pal().accent),
                        );
                    }

                    // Draw grip lines
                    let grip_color = if grip_resp.hovered() || grip_resp.has_focus() {
                        pal().text_primary
                    } else {
                        pal().text_secondary
                    };
                    let cx = grip_zone.center().x;
                    let cy = grip_zone.center().y;
                    for dy in [-6.0f32, -2.0, 2.0, 6.0] {
                        p.line_segment(
                            [
                                Pos2::new(cx - sc(7.0), cy + dy * s),
                                Pos2::new(cx + sc(7.0), cy + dy * s),
                            ],
                            Stroke::new(2.0, grip_color),
                        );
                    }

                    // ── Passive labels (no Sense allocations) ─────────
                    // Index number (1-based, monospace) at x+76
                    let idx_color = if is_selected {
                        pal().text_secondary
                    } else {
                        pal().text_tertiary
                    };
                    let idx_text = format!("{:>2}", pos + 1);
                    p.text(
                        Pos2::new(row_rect.left() + sc(76.0), row_rect.top() + row_h * 0.5),
                        egui::Align2::LEFT_CENTER,
                        idx_text,
                        theme::mono(12.0),
                        idx_color,
                    );

                    // Latency badge (right-aligned, only if > 0); the name
                    // is truncated below so the two never collide. Missing
                    // values use the current fonts so zoom scales them.
                    let badge_w = if entry.latency_samples() > 0 {
                        let text = format!("{} smp", entry.latency_samples());
                        #[cfg(test)]
                        badge_texts.push(text.clone());
                        let font = theme::mono(11.0);
                        let w = p
                            .layout_no_wrap(text.clone(), font.clone(), Color32::WHITE)
                            .size()
                            .x;
                        p.text(
                            Pos2::new(row_rect.right() - sc(ROW_BADGE_INSET), row_rect.top() + row_h * 0.5),
                            egui::Align2::RIGHT_CENTER,
                            text,
                            font,
                            pal().accent_secondary,
                        );
                        w
                    } else {
                        0.0
                    };

                    // Module name at x+102 — accent when selected (the pill
                    // carries selection), full brightness otherwise.
                    let name_x = row_rect.left() + sc(ROW_NAME_OFFSET);
                    let name_max_w =
                        row_rect.right() - sc(ROW_BADGE_INSET) - badge_w - sc(ROW_BADGE_GAP) - name_x;
                    let name_font = theme::sans_semibold(15.0);
                    let name_text = truncate_to_width(p, entry.name, name_font.clone(), name_max_w.max(0.0));
                    #[cfg(test)]
                    row_names.push(name_text.clone());
                    p.text(
                        Pos2::new(name_x, row_rect.top() + row_h * 0.5),
                        egui::Align2::LEFT_CENTER,
                        name_text,
                        name_font,
                        if is_selected { pal().accent } else { pal().text_primary },
                    );
                } // drop painter borrow

                // Record row rect for drag hit-testing.
                row_rects.push(row_rect);

                ui.add_space(sc(2.0));
                // egui already advanced past the row by item_spacing.y.
                let _ = gap_after_row;
            }
        });

    #[cfg(test)]
    {
        let mut g = test_probe::GEOMETRY.lock();
        g.row_rects = row_rects.clone();
        g.card_content_h = card_content_h;
        g.rack_w = rack_w;
        g.last_ui_max = ui.max_rect();
        g.rack_content_h = scroll_out.content_size.y;
        g.rack_viewport_h = scroll_out.inner_rect.height();
        g.rack_viewport_rect = scroll_out.inner_rect;
        g.rack_scroll_offset = scroll_out.state.offset.y;
        g.rack_scrollable = scrollable;
        g.row_names = row_names;
        g.badge_texts = badge_texts;
        g.focused_row = focused_row;
    }
    #[cfg(not(test))]
    let _ = scroll_out;

    // ── T6: Drag — compute insertion target and draw 4px gap bar ────────
    if new_drag.active {
        // Hit-test pointer against row rects.
        if let Some(ptr_pos) = ui.input(|i| i.pointer.hover_pos()) {
            for (pos, rect) in row_rects.iter().enumerate() {
                if ptr_pos.y >= rect.top() && ptr_pos.y < rect.bottom() {
                    new_drag.target_pos = if ptr_pos.y < rect.center().y {
                        pos
                    } else {
                        pos + 1
                    };
                    break;
                }
            }
        }

        // T4: Drag-edge autoscroll — proximity-linear speed.
        let edge_zone = 30.0 * s;
        let max_speed = 12.0 * s;
        if let Some(ptr_pos) = ui.input(|i| i.pointer.hover_pos()) {
            let top_dist = ptr_pos.y - rack_viewport_before.top();
            let bot_dist = rack_viewport_before.bottom() - ptr_pos.y;
            let speed = if top_dist >= 0.0 && top_dist < edge_zone {
                -max_speed * (1.0 - top_dist / edge_zone)
            } else if bot_dist >= 0.0 && bot_dist < edge_zone {
                max_speed * (1.0 - bot_dist / edge_zone)
            } else {
                0.0
            };
            if speed != 0.0 {
                ui.scroll_with_delta(Vec2::new(0.0, speed));
                ui.ctx().request_repaint();
            }
        }

        // T6: Draw the 4px gap insertion indicator.
        if !row_rects.is_empty() {
            let bar_height = 4.0;
            let (bar_y, bar_left, bar_right) = if new_drag.target_pos < row_rects.len() {
                let r = &row_rects[new_drag.target_pos];
                (r.top() - bar_height / 2.0, r.left(), r.right())
            } else if let Some(last) = row_rects.last() {
                (last.bottom() - bar_height / 2.0, last.left(), last.right())
            } else {
                (0.0, 0.0, 0.0)
            };
            let bar_rect = Rect::from_min_size(
                Pos2::new(bar_left, bar_y),
                Vec2::new(bar_right - bar_left, bar_height),
            );
            ui.painter().rect_filled(
                bar_rect,
                CornerRadius::same(2),
                pal().accent,
            );
        }

        // On release: commit the reorder only if the drag actually moved the
        // item past the threshold (a drag whose target equals its source is
        // a no-op and must not churn SharedOrder / module_order).
        if ui.input(|i| i.pointer.any_released()) {
            let target = new_drag.target_pos.min(order_snapshot.len().saturating_sub(1));
            let changed = new_drag.source_pos != target;
            if changed && new_drag.source_pos < order_snapshot.len() {
                let mut final_order = order_snapshot.clone();
                let item = final_order.remove(new_drag.source_pos);
                let target = target.min(final_order.len());
                final_order.insert(target, item);
                // Write to SharedOrder (audio thread reads this).
                *state.order.lock() = final_order.clone();
                // Also persist to params.module_order for nih-plug state save.
                *state.params.module_order.lock() = final_order;
            }
            new_drag.active = false;
            ui.memory_mut(|m| {
                m.data.remove::<DragState>(rack_press_id());
                if changed {
                    // T6: Reset pulse to 0.0 so it animates to 1.0 (landed row fades from lifted).
                    m.data.insert_temp(pulse_id, 0.0_f32);
                }
            });
            if changed {
                ui.ctx().request_repaint();
            }
        }
    }

    // T6: Keep repainting during drop pulse animation.
    if !drag.active && pulse > 0.01 && pulse < 0.99 {
        ui.ctx().request_repaint();
    }

    // ── Commit frame state ───────────────────────────────────────────────
    state.selected = new_selected;
    ui.memory_mut(|m| m.data.insert_temp(drag_id(), new_drag));
}

fn rack_press_id() -> egui::Id {
    egui::Id::new("akifx_rack_press")
}


#[cfg(test)]
pub(crate) mod test_probe {
    use super::*;
    #[derive(Clone)]
    pub(crate) struct Geometry {
        pub row_rects: Vec<Rect>,
        pub card_content_h: f32,
        pub rack_w: f32,
        pub last_ui_max: Rect,
        pub total_size: Vec2,
        pub title_rect: Rect,
        pub footer_rect: Rect,
        /// Rack scroll area: content height, viewport height, offset, and
        /// whether the list fell back to scrolling.
        pub rack_content_h: f32,
        pub rack_viewport_h: f32,
        pub rack_viewport_rect: Rect,
        pub rack_scroll_offset: f32,
        pub rack_scrollable: bool,
        /// Text actually painted for each row's module name (truncated when
        /// it did not fit).
        pub row_names: Vec<String>,
        /// Row index whose LED / selection / grip widget currently holds
        /// keyboard focus, if any.
        pub focused_row: Option<usize>,
        /// Title-bar text: PDC badge and latency badges painted this frame.
        pub pdc_text: String,
        pub badge_texts: Vec<String>,
        /// About floating window: visible this frame, its rect, and the
        /// in-window Close button rect.
        pub about_visible: bool,
        pub about_rect: Rect,
        pub about_close_rect: Rect,
        pub about_btn_rect: Rect,
        /// Footer control rects (for click tests).
        pub bypass_rect: Rect,
        pub zoom_rect: Rect,
        /// Whether the footer fell back to horizontal scrolling.
        pub footer_scrollable: bool,
        pub footer_plan: FooterPlan,
        /// Parameter panel header row (id chip + power pill + state chip):
        /// vertical centers of the three items and the row rect.
        pub header_label_cy: f32,
        pub header_toggle_cy: f32,
        pub header_state_cy: f32,
        pub header_row_rect: Rect,
        /// Meter block geometry: outer rect, 0 dB x, and the "0" label rect.
        pub meter_rect: Rect,
        pub meter_zero_x: f32,
        pub meter_label_rect: Rect,
        pub meter_bar_rects: [Rect; 2],
    }
    impl Default for Geometry {
        fn default() -> Self {
            Self {
                row_rects: Vec::new(),
                card_content_h: 0.0,
                rack_w: 0.0,
                last_ui_max: Rect::NOTHING,
                total_size: Vec2::ZERO,
                title_rect: Rect::NOTHING,
                footer_rect: Rect::NOTHING,
                rack_content_h: 0.0,
                rack_viewport_h: 0.0,
                rack_viewport_rect: Rect::NOTHING,
                rack_scroll_offset: 0.0,
                rack_scrollable: false,
                row_names: Vec::new(),
                focused_row: None,
                pdc_text: String::new(),
                badge_texts: Vec::new(),
                about_visible: false,
                about_rect: Rect::NOTHING,
                about_close_rect: Rect::NOTHING,
                about_btn_rect: Rect::NOTHING,
                bypass_rect: Rect::NOTHING,
                zoom_rect: Rect::NOTHING,
                footer_scrollable: false,
                footer_plan: FooterPlan { bypass_w: 0.0, gain_w: 0.0, meter_w: 0.0, content_w: 0.0, overflows: false },
                header_label_cy: 0.0,
                header_toggle_cy: 0.0,
                header_state_cy: 0.0,
                header_row_rect: Rect::NOTHING,
                meter_rect: Rect::NOTHING,
                meter_zero_x: 0.0,
                meter_label_rect: Rect::NOTHING,
                meter_bar_rects: [Rect::NOTHING; 2],
            }
        }
    }
    pub(crate) static GEOMETRY: parking_lot::Mutex<Geometry> =
        parking_lot::Mutex::new(Geometry {
            row_rects: Vec::new(),
            card_content_h: 0.0,
            rack_w: 0.0,
            last_ui_max: Rect::NOTHING,
            total_size: Vec2::ZERO,
            title_rect: Rect::NOTHING,
            footer_rect: Rect::NOTHING,
            rack_content_h: 0.0,
            rack_viewport_h: 0.0,
            rack_viewport_rect: Rect::NOTHING,
            rack_scroll_offset: 0.0,
            rack_scrollable: false,
            row_names: Vec::new(),
            focused_row: None,
            pdc_text: String::new(),
            badge_texts: Vec::new(),
            about_visible: false,
            about_rect: Rect::NOTHING,
            about_close_rect: Rect::NOTHING,
            about_btn_rect: Rect::NOTHING,
            bypass_rect: Rect::NOTHING,
            zoom_rect: Rect::NOTHING,
            footer_scrollable: false,
            footer_plan: FooterPlan { bypass_w: 0.0, gain_w: 0.0, meter_w: 0.0, content_w: 0.0, overflows: false },
            header_label_cy: 0.0,
            header_toggle_cy: 0.0,
            header_state_cy: 0.0,
            header_row_rect: Rect::NOTHING,
            meter_rect: Rect::NOTHING,
            meter_zero_x: 0.0,
            meter_label_rect: Rect::NOTHING,
            meter_bar_rects: [Rect::NOTHING; 2],
        });
    impl Geometry {
        pub fn reset(&mut self) {
            *self = Geometry::default();
        }
    }
}

// ---------------------------------------------------------------------------
// Parameter panel — right side, shows ONLY the selected entry's params
// ---------------------------------------------------------------------------

fn render_param_panel(ui: &mut egui::Ui, setter: &ParamSetter, state: &mut EditorState) {
    let p = pal();
    // Resolve the selected entry: state.selected is a module index.
    // Find its position in the current processing order.
    let order_snapshot = state.order.lock().clone();
    let visual_order = ordered_entries(&state.entries, &order_snapshot);
    let selected_pos = position_of_module(&order_snapshot, state.selected)
        .unwrap_or(0)
        .min(visual_order.len().saturating_sub(1));
    let entry = if let Some(e) = visual_order.get(selected_pos) {
        e
    } else {
        ui.add_space(16.0);
        ui.label(
            RichText::new("No module selected.")
                .font(theme::body(13.0))
                .color(p.text_tertiary),
        );
        return;
    };

    ui.add_space(12.0);

    // Module name heading (Fraunces SemiBold).
    ui.label(
        RichText::new(entry.name)
            .font(theme::heading(26.0))
            .color(p.text_primary)
            .strong(),
    );

    // Module intro description
    if let Some(intro) = descriptions::module_intro(entry.id_prefix) {
        ui.label(
            RichText::new(intro)
                .font(theme::body(13.5))
                .color(p.text_secondary),
        );
    }

    // Live spectrum + threshold curve for the Spectral Compressor.
    if entry.id_prefix == "spectral_compressor" {
        render_spectrum_view(ui, state);
    }

    // Id prefix chip + power toggle + state chip.
    //
    // All three sit on one centred baseline: egui's `horizontal` sizes the
    // row from its first widget (a 14pt label is ~18px tall) while the 28px
    // power pill and the status chip are taller, so the label would ride
    // ~4px above the pill. Allocate the row at the pill's own height (scaled)
    // and vertically centre each item inside it.
    ui.add_space(4.0);
    let row_h = sc(28.0);
    ui.allocate_ui_with_layout(
        Vec2::new(ui.available_width(), row_h),
        egui::Layout::left_to_right(egui::Align::Center).with_cross_justify(true),
        |ui| {
            // Every child is a fixed-height cell centred vertically by the
            // row's `Align::Center`, so no mixed line heights can lift a
            // label off the pill's midline.
            let (label_w, _) = ui
                .painter()
                .layout_no_wrap(
                    humanize_name(entry.id_prefix),
                    theme::sans_semibold(12.0),
                    p.text_tertiary,
                )
                .size()
                .into();
            let (lbl_rect, _) = ui.allocate_exact_size(
                Vec2::new(label_w, row_h),
                egui::Sense::hover(),
            );
            #[cfg(test)]
            { let mut g = test_probe::GEOMETRY.lock(); g.header_label_cy = lbl_rect.center().y; g.header_row_rect = lbl_rect; }
            ui.painter().text(
                Pos2::new(lbl_rect.left(), lbl_rect.center().y),
                egui::Align2::LEFT_CENTER,
                humanize_name(entry.id_prefix),
                theme::sans_semibold(12.0),
                p.text_tertiary,
            );
            ui.add_space(8.0);

            // Mini power toggle — wired to the same bypass flag as the rack.
            let is_active = !entry.bypass.load(Ordering::Relaxed);
            let tog_resp = theme::power_toggle(ui, is_active);
            #[cfg(test)]
            { test_probe::GEOMETRY.lock().header_toggle_cy = tog_resp.rect.center().y; }
            if tog_resp
                .on_hover_text(
                    "Enable / disable \u{2014} disabled effects use zero CPU",
                )
                .clicked()
            {
                entry.bypass.store(is_active, Ordering::Relaxed);
                // Persist the new state so the host saves it.
                crate::gui::state::sync_persisted_enabled(state.params.as_ref(), &state.entries);
                ui.ctx().request_repaint();
            }

            ui.add_space(8.0);
            let (label, color) = if is_active {
                ("ACTIVE", p.accent)
            } else {
                ("BYPASSED", p.text_tertiary)
            };
            let (state_w, _) = ui
                .painter()
                .layout_no_wrap(
                    label.to_owned(),
                    theme::sans_semibold(12.0),
                    color,
                )
                .size()
                .into();
            let (state_rect, _) = ui.allocate_exact_size(
                Vec2::new(state_w, row_h),
                egui::Sense::hover(),
            );
            #[cfg(test)]
            { test_probe::GEOMETRY.lock().header_state_cy = state_rect.center().y; }
            ui.painter().text(
                Pos2::new(state_rect.left(), state_rect.center().y),
                egui::Align2::LEFT_CENTER,
                label,
                theme::sans_semibold(12.0),
                color,
            );
        },
    );

    ui.add_space(8.0);
    ui.separator();
    ui.add_space(4.0);

    // Scrollable parameter list — iterates ONLY this entry's params.
    // T1: id_salt per module so each module's param scroll is independent.
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .id_salt(entry.id_prefix)
        .show(ui, |ui| {
            let params: &dyn Params = entry.params.as_ref();
            let mut has_params = false;
            let mut prev_nesting = String::new();
            let mut last_header: Option<String> = None;

            for (name, param_ptr, nesting) in params.param_map() {
                // Safety: param_ptr comes from param_map() on a valid Params object.
                let flags = unsafe { param_ptr.flags() };
                if flags.contains(ParamFlags::HIDE_IN_GENERIC_UI) {
                    continue;
                }

                has_params = true;

                // Group header on nesting change; remember its text so the
                // first row's label is not the same word twice.
                if nesting != prev_nesting {
                    // Entering a deeper group — add separator + label.
                    ui.add_space(4.0);
                    ui.separator();
                    ui.add_space(2.0);
                    let group = param_group_label(&name);
                    last_header = Some(humanize_name(group));
                    ui.label(
                        RichText::new(last_header.as_deref().unwrap_or(""))
                            .font(theme::sans_semibold(11.0))
                            .color(p.text_secondary),
                    );
                    prev_nesting = nesting;
                }

                ui.add_space(4.0);
                let name_lower = name.to_lowercase();
                let label_text = humanize_name(&name);
                if Some(&label_text) != last_header.as_ref() {
                    ui.label(
                        RichText::new(label_text)
                            .font(theme::sans_medium(14.5))
                            .color(p.text_primary),
                    );
                }
                // Only the first row of a group can share the header's word.
                last_header = None;

                // Safety: param_ptr is valid — it comes from param_map() on a valid Params.
                let resp = unsafe {
                    render_param_widget(ui, setter, &param_ptr)
                };
                // T7: Attach param tooltip if available
                if let Some(tip) = descriptions::param_tip(entry.id_prefix, &name_lower) {
                    resp.on_hover_text(tip);
                }
            }

            if !has_params {
                ui.add_space(16.0);
                ui.label(
                    RichText::new("No parameters available for this module.")
                        .font(theme::body(12.5))
                        .color(p.text_tertiary),
                );
            }
            // Breathing room at the end of the scroll so the last row never
            // sits flush against the card's inner bezel.
            ui.add_space(theme::space::S6);
        });
}

/// Render a single parameter with the appropriate Aki widget: ramp-gradient
/// slider (float/int), segmented selector (enum, when the variant count fits),
/// or pill switch (bool).
///
/// # Safety
///
/// `param_ptr` must point to a valid parameter.
unsafe fn render_param_widget(ui: &mut egui::Ui, setter: &ParamSetter, param_ptr: &ParamPtr) -> egui::Response {
    match param_ptr {
        ParamPtr::FloatParam(p) => widgets::float_slider(ui, setter, &**p),
        ParamPtr::IntParam(p) => widgets::int_slider(ui, setter, &**p),
        ParamPtr::BoolParam(p) => {
            let param = unsafe { &**p };
            let value = param.value();
            widgets::bool_switch(ui, value, |v| {
                setter.begin_set_parameter(param);
                setter.set_parameter(param, v);
                setter.end_set_parameter(param);
            })
        }
        ParamPtr::EnumParam(p) => {
            let param = unsafe { &**p };
            // Segmented selector when the variant count fits a row; a plain
            // normalized slider otherwise.
            let steps = param.step_count();
            if let Some(k) = steps.filter(|k| *k > 0 && *k <= 7) {
                let current = (param.modulated_normalized_value() * k as f32).round().clamp(0.0, k as f32) as usize;
                let options: Vec<String> = (0..=k)
                    .map(|i| param.normalized_value_to_string(i as f32 / k as f32, false))
                    .collect();
                widgets::segmented(ui, current, &options, |idx| {
                    setter.begin_set_parameter(param);
                    setter.set_parameter(param, idx as i32);
                    setter.end_set_parameter(param);
                })
            } else {
                let value = param.modulated_normalized_value();
                widgets::param_slider(
                    ui,
                    value,
                    param.default_normalized_value(),
                    None,
                    &param.normalized_value_to_string(value, true),
                    |g, n| match g {
                        widgets::SliderGesture::Begin => setter.begin_set_parameter(param),
                        widgets::SliderGesture::Set => setter.set_parameter_normalized(param, n),
                        widgets::SliderGesture::End => setter.end_set_parameter(param),
                    },
                )
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Spectrum view (Spectral Compressor)
// ---------------------------------------------------------------------------

/// Draw the live input spectrum with the downwards threshold curve overlaid,
/// on a logarithmic frequency axis (20 Hz .. Nyquist), on a contrast panel
/// with a market-EQ style grid: labeled 100/1k/10k columns, faint octave
/// columns, and dB rows every 20 dB. This is the tuning surface for the
/// per-bin compressor: bands above the curve get compressed.
fn render_spectrum_view(ui: &mut egui::Ui, state: &EditorState) {
    const MIN_FREQ: f32 = 20.0;
    const TOP_DB: f32 = 0.0;
    const BOTTOM_DB: f32 = -100.0;
    /// Path thinning cap (design budget: ≤420 points).
    const MAX_POINTS: usize = 420;

    let Some(view) = state.spectrum_view.as_ref() else {
        return;
    };
    let snapshot = view.latest();
    if snapshot.magnitudes_db.is_empty() {
        return; // nothing published yet
    }

    let s = ui_scale();
    ui.add_space(sc(8.0));
    let width = ui.available_width();
    let height = 175.0 * s;
    let (rect, _resp) = ui.allocate_exact_size(Vec2::new(width, height), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    let p = pal();
    let on_contrast = theme::with_alpha(p.text_on_contrast, 0.08);

    // Contrast panel (visual anchor per §11.3)
    painter.rect_filled(rect, theme::radius::MD, p.surface_contrast);

    let nyquist = snapshot.sample_rate * 0.5;
    if snapshot.sample_rate <= 0.0 || nyquist <= MIN_FREQ {
        return;
    }

    // Frequency (log) -> x, dB -> y.
    let log_min = MIN_FREQ.ln();
    let log_max = nyquist.ln();
    let x_of = |freq: f32| -> f32 {
        let t = (freq.max(MIN_FREQ).ln() - log_min) / (log_max - log_min);
        rect.left() + rect.width() * t.clamp(0.0, 1.0)
    };
    let y_of = |db: f32| -> f32 {
        let t = (db - BOTTOM_DB) / (TOP_DB - BOTTOM_DB);
        rect.bottom() - rect.height() * t.clamp(0.0, 1.0)
    };

    // Silence gate: skip curve tessellation while the last two frames were
    // silent (grid + legend still render once). State lives in egui frame
    // memory so this stays a shared-borrow function.
    let frame_max = snapshot
        .magnitudes_db
        .iter()
        .fold(f32::NEG_INFINITY, |a, &b| a.max(b));
    let silent = frame_max < BOTTOM_DB + 1.0;
    let silent_flag_id = egui::Id::new("akifx_spectrum_silent");
    let was_silent = ui.memory(|m| m.data.get_temp::<bool>(silent_flag_id).unwrap_or(false));
    let redraw_curves = !(silent && was_silent);
    ui.memory_mut(|m| m.data.insert_temp(silent_flag_id, silent));

    // ── Grid ─────────────────────────────────────────────────────────────
    let label_font = theme::mono(10.0);
    for &freq in &[100.0f32, 1000.0, 10000.0] {
        if freq >= nyquist {
            continue;
        }
        let x = x_of(freq);
        // Bold labeled columns
        painter.line_segment(
            [egui::pos2(x, rect.top() + 14.0), egui::pos2(x, rect.bottom() - 14.0)],
            Stroke::new(1.0, theme::with_alpha(p.text_on_contrast, 0.22)),
        );
        let text = if freq >= 1000.0 {
            format!("{}k", freq / 1000.0)
        } else {
            format!("{}", freq)
        };
        painter.text(
            egui::pos2(x + 3.0, rect.bottom() - 8.0),
            egui::Align2::LEFT_CENTER,
            text,
            label_font.clone(),
            theme::with_alpha(p.text_on_contrast, 0.45),
        );
    }
    for decade in [10.0f32, 100.0, 1000.0, 10000.0] {
        for mult in [2.0f32, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0] {
            let freq = decade * mult;
            if freq < MIN_FREQ || freq >= nyquist || freq == 100.0 || freq == 1000.0 || freq == 10000.0 {
                continue;
            }
            let x = x_of(freq);
            painter.line_segment(
                [egui::pos2(x, rect.top() + 14.0), egui::pos2(x, rect.bottom() - 14.0)],
                Stroke::new(0.5, on_contrast),
            );
        }
    }
    // dB rows every 20 dB
    for db in [-20.0f32, -40.0, -60.0, -80.0] {
        let y = y_of(db);
        painter.line_segment(
            [egui::pos2(rect.left() + 4.0, y), egui::pos2(rect.right() - 4.0, y)],
            Stroke::new(0.5, on_contrast),
        );
        painter.text(
            egui::pos2(rect.left() + 6.0, y - 1.0),
            egui::Align2::LEFT_BOTTOM,
            format!("{}", db as i32),
            label_font.clone(),
            theme::with_alpha(p.text_on_contrast, 0.35),
        );
    }
    // 0 dB top reference (emphasized)
    painter.line_segment(
        [egui::pos2(rect.left() + 4.0, rect.top() + 3.0), egui::pos2(rect.right() - 4.0, rect.top() + 3.0)],
        Stroke::new(1.0, theme::with_alpha(p.text_on_contrast, 0.30)),
    );

    // ── Curves (per-pixel-column max pooling, ≤420 points) ───────────────
    if redraw_curves {
        let bins = &snapshot.magnitudes_db;
        let width_per_bin = nyquist * 2.0 / snapshot.window_size.max(1) as f32;
        let n_cols = (rect.width() as usize).clamp(2, MAX_POINTS);
        let mut pooled: Vec<f32> = vec![BOTTOM_DB; n_cols];
        for (bin, &db) in bins.iter().enumerate().skip(1) {
            let freq = (bin as f32 + 0.5) * width_per_bin;
            if freq < MIN_FREQ {
                continue;
            }
            let col = (((x_of(freq) - rect.left()) / rect.width()) * n_cols as f32) as usize;
            if let Some(slot) = pooled.get_mut(col.min(n_cols - 1)) {
                if db > *slot {
                    *slot = db;
                }
            }
        }

        // Filled area under the spectrum: vertical ramp fade (grad_b 35% at
        // the curve → transparent at the bottom).
        let mut mesh = egui::Mesh::default();
        let base_y = rect.bottom() - 1.0;
        for (col, &db) in pooled.iter().enumerate() {
            let x = rect.left() + (col as f32 + 0.5) / n_cols as f32 * rect.width();
            let y = y_of(db.max(BOTTOM_DB));
            mesh.colored_vertex(egui::pos2(x, y), theme::with_alpha(p.grad_b, 0.35));
            mesh.colored_vertex(egui::pos2(x, base_y), theme::with_alpha(p.grad_b, 0.0));
        }
        for col in 0..(n_cols - 1) {
            let a = (col * 2) as u32;
            let b = a + 1;
            let c = a + 2;
            let d = a + 3;
            mesh.indices.push(a);
            mesh.indices.push(b);
            mesh.indices.push(c);
            mesh.indices.push(c);
            mesh.indices.push(b);
            mesh.indices.push(d);
        }
        painter.add(egui::Shape::mesh(mesh));

        // Spectrum stroke on top of the fill
        let points: Vec<egui::Pos2> = pooled
            .iter()
            .enumerate()
            .map(|(col, &db)| {
                let x = rect.left() + (col as f32 + 0.5) / n_cols as f32 * rect.width();
                egui::pos2(x, y_of(db.max(BOTTOM_DB)))
            })
            .collect();
        if points.len() >= 2 {
            painter.add(egui::Shape::line(points, Stroke::new(1.5, p.grad_b)));
        }

        // Threshold curve overlay (warm accent), same pooling
        let thresholds = &snapshot.thresholds_db;
        if !thresholds.is_empty() {
            let mut pooled_t: Vec<f32> = vec![0.0; n_cols];
            let mut filled: Vec<bool> = vec![false; n_cols];
            for (bin, &db) in thresholds.iter().enumerate() {
                let freq = (bin as f32 + 0.5) * width_per_bin;
                if freq < MIN_FREQ {
                    continue;
                }
                let col = (((x_of(freq) - rect.left()) / rect.width()) * n_cols as f32) as usize;
                if col < n_cols && (!filled[col] || db > pooled_t[col]) {
                    pooled_t[col] = db;
                    filled[col] = true;
                }
            }
            let t_points: Vec<egui::Pos2> = pooled_t
                .iter()
                .enumerate()
                .filter(|(col, _)| filled[*col])
                .map(|(col, &db)| {
                    let x = rect.left() + (col as f32 + 0.5) / n_cols as f32 * rect.width();
                    egui::pos2(x, y_of(db.clamp(BOTTOM_DB, TOP_DB)))
                })
                .collect();
            if t_points.len() >= 2 {
                painter.add(egui::Shape::line(t_points, Stroke::new(1.5, p.accent_tertiary)));
            }
        }
    } else {
        // Keep repainting occasionally so the gate releases as soon as audio
        // returns (the analyzer republishes every few blocks).
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
    }

    // ── Legend + neon edge (raw ramp: the panel is dark in every theme) ──
    paint::neon_edge_colored(ui.painter(), rect, p.grad_a, p.grad_c);
    let legend_y = rect.top() + 9.0;
    // Right-aligned text so the labels never clip against the panel edge.
    painter.text(
        egui::pos2(rect.right() - 12.0, legend_y),
        egui::Align2::RIGHT_CENTER,
        "THRESHOLD",
        label_font.clone(),
        theme::with_alpha(p.text_on_contrast, 0.55),
    );
    painter.circle_filled(egui::pos2(rect.right() - 86.0, legend_y), 3.5, p.accent_tertiary);
    painter.text(
        egui::pos2(rect.right() - 96.0, legend_y),
        egui::Align2::RIGHT_CENTER,
        "SPECTRUM",
        label_font.clone(),
        theme::with_alpha(p.text_on_contrast, 0.55),
    );
    painter.circle_filled(egui::pos2(rect.right() - 170.0, legend_y), 3.5, p.grad_b);

    // Frame
    painter.rect_stroke(
        rect,
        theme::radius::MD,
        Stroke::new(1.0, on_contrast),
        egui::StrokeKind::Inside,
    );
}

// ---------------------------------------------------------------------------
// Peak meters
// ---------------------------------------------------------------------------

/// Draw the L/R output peak meters on a dB-linear scale (−60…+6 dBFS, 0 dB
/// reference line, red over-0 segment, latched clip bar). Peaks come from the
/// audio thread's atomics; the shown value attacks instantly and decays
/// smoothly in the GUI. Click the meter to clear the clip latch.
fn meter_pair_sized(ui: &mut egui::Ui, state: &mut EditorState, width: f32) {
    let p = pal();
    let peaks = [state.peak_l.load(Ordering::Relaxed), state.peak_r.load(Ordering::Relaxed)];
    let shown = [state.meter_db_l, state.meter_db_r];

    let s = ui_scale();
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(width, 44.0 * s), egui::Sense::click());
    if resp.clicked() {
        state.clip_latched = false;
    }

    // Update decay state (fast attack, fixed per-frame release).
    for (i, peak) in peaks.iter().enumerate() {
        let target_db = if *peak <= 1.0e-5 {
            METER_MIN_DB
        } else {
            (20.0 * peak.log10()).clamp(METER_MIN_DB, METER_MAX_DB)
        };
        let next = if target_db > shown[i] {
            target_db
        } else {
            (shown[i] - METER_DECAY_DB_PER_FRAME).max(target_db)
        };
        if i == 0 {
            state.meter_db_l = next;
        } else {
            state.meter_db_r = next;
        }
    }
    if peaks[0] > 1.0 || peaks[1] > 1.0 {
        state.clip_latched = true;
    }

    let painter = ui.painter_at(rect);
    #[cfg(test)]
    { test_probe::GEOMETRY.lock().meter_rect = rect; }
    let left_pad = 28.0 * s;
    let right_pad = 58.0 * s;
    let db_x = |db: f32| -> f32 {
        let t = (db - METER_MIN_DB) / (METER_MAX_DB - METER_MIN_DB);
        rect.left() + left_pad + t.clamp(0.0, 1.0) * (rect.width() - left_pad - right_pad)
    };

    // A readable empty trough: the old dark `surface_contrast` track looked
    // like a full-level bar while the readout said -inf. An unfilled track is
    // now the same light rail trough the sliders use (with a 1px border), and
    // only actual signal paints a fill inside it.
    let trough = theme::rail_trough();
    let hot_fill = theme::meter_hot();
    let track_border = Stroke::new(1.0, theme::with_alpha(p.border, 0.85));
    let zero_x = db_x(0.0);

    // Vertical layout inside the 44pt meter box: a 15pt label band on top,
    // then two 10pt bars with a 2pt gap, leaving 6pt at the bottom.
    let bar_h = 10.0 * s;

    for i in 0..2 {
        let bar_db = if i == 0 { state.meter_db_l } else { state.meter_db_r };
        let y = rect.top() + 16.0 * s + i as f32 * 12.0 * s;
        let track = Rect::from_min_max(
            Pos2::new(db_x(METER_MIN_DB), y),
            Pos2::new(db_x(METER_MAX_DB), y + bar_h),
        );
        #[cfg(test)]
        { test_probe::GEOMETRY.lock().meter_bar_rects[i] = track; }

        // Empty trough (unfilled rail): light rail color + hairline border.
        painter.rect_filled(track, 2.0 * s, trough);
        painter.rect_stroke(track, 2.0 * s, track_border, egui::StrokeKind::Inside);

        // Fill from the left up to the shown level: accent below 0 dB and the
        // deepened hot red above 0 dB. When the meter is silent (shown value
        // is METER_MIN_DB) there is no fill at all and the trough stays empty.
        let shown_x = db_x(bar_db);
        let level_t = ((bar_db - METER_MIN_DB) / (METER_MAX_DB - METER_MIN_DB)).clamp(0.0, 1.0);
        if level_t > 0.001 {
            let fill = Rect::from_min_max(
                Pos2::new(track.left(), track.top()),
                Pos2::new(shown_x.max(track.left()), track.bottom()),
            );
            if fill.width() > 0.5 {
                let clip_painter = painter.clone().with_clip_rect(fill.intersect(track));
                clip_painter.rect_filled(
                    Rect::from_min_max(track.min, Pos2::new(zero_x.min(shown_x), track.bottom())),
                    2.0 * s,
                    p.accent,
                );
                if shown_x > zero_x {
                    clip_painter.rect_filled(
                        Rect::from_min_max(Pos2::new(zero_x, track.top()), Pos2::new(shown_x, track.bottom())),
                        2.0 * s,
                        hot_fill,
                    );
                }
            }
        }
        // Re-stroke the trough outline after the fill so the rounded ends
        // stay crisp where the fill meets the track edge.
        painter.rect_stroke(track, 2.0 * s, track_border, egui::StrokeKind::Inside);

        // Channel letter + numeric readout (secondary text, high contrast on
        // the frosted strip).
        painter.text(
            Pos2::new(rect.left() + 8.0 * s, y + bar_h * 0.5),
            egui::Align2::LEFT_CENTER,
            if i == 0 { "L" } else { "R" },
            theme::mono_medium(11.5),
            p.text_secondary,
        );
        let db_text = if bar_db <= METER_MIN_DB + 0.5 {
            "-\u{221e}".to_owned()
        } else {
            format!("{:+.1}", bar_db)
        };
        painter.text(
            Pos2::new(track.right() + 6.0 * s, y + bar_h * 0.5),
            egui::Align2::LEFT_CENTER,
            db_text,
            theme::mono(11.5),
            p.text_secondary,
        );
    }

    // 0 dB reference tick: a double-stroked mark (dark outer + light core) so
    // it stays readable both on the light trough and on top of the dark
    // accent/hot fills. Drawn after the bars so it stays visible.
    theme::reference_tick(
        &painter,
        zero_x,
        rect.top() + 14.0 * s,
        rect.top() + 40.0 * s,
        (3.0 * s).max(2.0),
    );
    // 0 dB label: full-strength primary text on a tiny trough-coloured chip,
    // centred in the label band directly over the tick (never clipped: the
    // band is 15pt tall and the glyph ~12pt).
    let label_galley = painter.layout_no_wrap(
        "0".to_owned(),
        theme::mono(10.0),
        p.text_primary,
    );
    let label_center = Pos2::new(zero_x, rect.top() + 7.5 * s);
    let label_rect = Rect::from_center_size(
        label_center,
        label_galley.size() + Vec2::new(6.0 * s, 2.0 * s),
    );
    #[cfg(test)]
    { let mut g = test_probe::GEOMETRY.lock(); g.meter_zero_x = zero_x; g.meter_label_rect = label_rect; }
    painter.rect_filled(label_rect, 2.0 * s, trough);
    painter.galley(
        label_center - label_galley.size() * 0.5,
        label_galley,
        p.text_primary,
    );

    // Latched clip bar across the top
    if state.clip_latched {
        let clip_rect = Rect::from_min_max(
            Pos2::new(rect.left() + left_pad, rect.top() + 0.5 * s),
            Pos2::new(rect.right() - right_pad, rect.top() + 3.0 * s),
        );
        painter.rect_filled(clip_rect, 1.0, p.error);
    }

    resp.on_hover_text(
        "Output peaks after processing (dBFS, \u{2212}60\u{2026}+6). Click to clear the clip indicator.",
    );
}

// ---------------------------------------------------------------------------
// Footer
// ---------------------------------------------------------------------------

/// Planned widths (in points, already zoom-scaled) for one footer row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FooterPlan {
    /// Width of the GLOBAL BYPASS pill.
    bypass_w: f32,
    /// Width of the master-gain slider block.
    gain_w: f32,
    /// Width of the L/R meter block.
    meter_w: f32,
    /// Total content width (may exceed the available width → horizontal scroll).
    content_w: f32,
    /// Whether the natural layout overflows and needs a horizontal scroll bar.
    overflows: bool,
}

/// Lay out the footer controls for `avail` points of width. All dimensions are
/// pre-scaled by `s`. The natural layout gives the bypass pill exactly the
/// room its text needs, the gain slider `gain_natural`, the meter
/// `meter_natural`, and puts the right cluster (About + zoom) at the far right.
/// When that overflows, the gain slider shrinks first down to `gain_min`; if
/// the content still does not fit, `overflows` is set and the caller wraps the
/// row in a horizontal ScrollArea so every control stays reachable.
#[allow(clippy::too_many_arguments)]
fn footer_plan(
    avail: f32,
    s: f32,
    master_w: f32,
    #[allow(unused_variables)] bypass_min: f32,
    bypass_w: f32,
    gain_natural: f32,
    gain_min: f32,
    meter_natural: f32,
    meter_min: f32,
    right_w: f32,
) -> FooterPlan {
    let gap = |v: f32| v * s;
    // Left fixed gaps: S4 before MASTER, S3 after, S4 after bypass, S4 after
    // gain, S4 after meter. Right cluster brings its own S4.
    let fixed_gaps = gap(theme::space::S4) * 4.0 + gap(theme::space::S3);
    let non_gain = gap(theme::space::S4)
        + master_w
        + gap(theme::space::S3)
        + bypass_w
        + gap(theme::space::S4)
        + gap(theme::space::S4)
        + meter_natural
        + right_w
        + gap(theme::space::S4);
    let _ = fixed_gaps;
    let natural = non_gain + gain_natural;
    if natural <= avail {
        return FooterPlan {
            bypass_w,
            gain_w: gain_natural,
            meter_w: meter_natural,
            content_w: natural,
            overflows: false,
        };
    }
    // Shrink the gain slider first, then the meter (their readouts stay legible
    // down to their minimum widths).
    let gain_first = (avail - non_gain).clamp(gain_min.min(gain_natural), gain_natural);
    let total_with_gain = non_gain + gain_first;
    if total_with_gain <= avail {
        return FooterPlan {
            bypass_w,
            gain_w: gain_first,
            meter_w: meter_natural,
            content_w: total_with_gain,
            overflows: false,
        };
    }
    // Shrink the meter as well.
    let deficit = total_with_gain - avail;
    let meter_shrunk = (meter_natural - deficit).clamp(meter_min.min(meter_natural), meter_natural);
    let total = non_gain + gain_first - meter_natural + meter_shrunk;
    if total <= avail {
        return FooterPlan {
            bypass_w,
            gain_w: gain_first,
            meter_w: meter_shrunk,
            content_w: total,
            overflows: false,
        };
    }
    // Still too wide: scroll horizontally with the smallest sane sizes.
    let min_content = non_gain - meter_natural + meter_min.min(meter_natural) + gain_min.min(gain_natural);
    FooterPlan {
        bypass_w,
        gain_w: gain_min.min(gain_natural),
        meter_w: meter_min.min(meter_natural),
        content_w: min_content.max(avail),
        overflows: true,
    }
}

fn render_footer(ui: &mut egui::Ui, setter: &ParamSetter, state: &mut EditorState) {
    let p = pal();
    let s = ui_scale();
    let bypassed = state.params.global_bypass.value();
    let bypass_label = if bypassed {
        "GLOBAL BYPASS \u{00b7} ON"
    } else {
        "GLOBAL BYPASS \u{00b7} OFF"
    };
    let bypass_text_w = text_width(ui, bypass_label, theme::mono_medium(14.0));
    let bypass_w = (bypass_text_w + sc(28.0)).max(sc(192.0));
    let master_w = text_width(
        ui,
        &theme::eyebrow_text("Master"),
        theme::sans_semibold(11.0),
    );
    let about_text_w = text_width(ui, "About", theme::body(14.0));
    let about_w = about_text_w + sc(16.0);
    let zoom_w = (text_width(ui, "200%", theme::mono_medium(14.0)) + sc(20.0)).max(sc(72.0));
    // Keep the right cluster clear of ResizableWindow's bottom-right resize
    // grip (26pt corner painted over the footer): the last control must end
    // at least one corner-width plus a small gap left of the window edge.
    let corner_reserve = (sc(theme::RESIZE_CORNER_SIZE) + sc(theme::space::S2))
        .max(sc(theme::space::S4));
    let right_w = corner_reserve + about_w + sc(10.0) + zoom_w;

    let avail = ui.available_width();
    let plan = footer_plan(
        avail,
        s,
        master_w,
        sc(150.0),
        bypass_w,
        sc(280.0),
        sc(140.0),
        sc(250.0),
        sc(170.0),
        right_w,
    );

    let mut draw_footer = |ui: &mut egui::Ui, plan: FooterPlan| {
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.add_space(sc(theme::space::S4));

            ui.label(theme::eyebrow("Master"));
            ui.add_space(sc(theme::space::S3));

            // Global bypass: one control for the whole chain (bit-identical
            // passthrough, automatable by the host). Engaged = warning tint
            // plus the single shimmer edge on screen (the chain is "alive but
            // muted"). The pill is as wide as its label needs at this zoom.
            let (bp_rect, bp_resp) =
                ui.allocate_exact_size(Vec2::new(plan.bypass_w, sc(36.0)), egui::Sense::click());
            #[cfg(test)]
            { test_probe::GEOMETRY.lock().bypass_rect = bp_rect; }
            let bp_painter = ui.painter_at(bp_rect);
            bp_painter.rect_filled(
                bp_rect,
                theme::radius::SM,
                if bypassed {
                    theme::with_alpha(p.warning, 0.12)
                } else {
                    Color32::TRANSPARENT
                },
            );
            bp_painter.rect_stroke(
                bp_rect,
                theme::radius::SM,
                Stroke::new(1.0, if bypassed { p.warning } else { p.border }),
                egui::StrokeKind::Inside,
            );
            if bypassed {
                let phase = (ui.input(|i| i.time) % 5.0) / 5.0;
                paint::shimmer_edge(&bp_painter, bp_rect, phase as f32);
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(33));
            }
            bp_painter.text(
                bp_rect.center(),
                egui::Align2::CENTER_CENTER,
                bypass_label,
                theme::mono_medium(14.0),
                if bypassed { p.warning } else { p.text_primary },
            );
            if bp_resp.has_focus() {
                theme::focus_ring(&bp_painter, bp_rect, CornerRadius::same(theme::radius::SM as u8));
            }
            if bp_resp
                .on_hover_text("Bypass the entire chain (bit-identical passthrough). Automatable.")
                .clicked()
            {
                setter.begin_set_parameter(&state.params.global_bypass);
                setter.set_parameter(&state.params.global_bypass, !bypassed);
                setter.end_set_parameter(&state.params.global_bypass);
                ui.ctx().request_repaint();
            }

            ui.add_space(sc(theme::space::S4));

            // Master gain slider (same Aki slider as the param panel)
            ui.allocate_ui_with_layout(
                Vec2::new(plan.gain_w, sc(34.0)),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    let gain_resp = widgets::float_slider(ui, setter, &state.params.gain.gain);
                    gain_resp.on_hover_text("Master output gain");
                },
            );

            ui.add_space(sc(theme::space::S4));

            // Stereo output peak meters (fed by the audio thread's atomics).
            meter_pair_sized(ui, state, plan.meter_w);

            // Right-aligned cluster: UI zoom cycle, About. The leading
            // right-to-left space reserves the resize corner so the About
            // button never sits under it.
            // (Parent scope — the only interactable zone verified reliable.)
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(corner_reserve);

                // About ghost button
                let about_btn = ui.add(
                    egui::Button::new(
                        RichText::new("About")
                            .font(theme::body(14.0))
                            .color(p.text_secondary),
                    )
                    .fill(Color32::TRANSPARENT)
                    .stroke(Stroke::new(1.0, p.border))
                    .min_size(Vec2::new(about_w, sc(28.0))),
                );
                if about_btn.has_focus() {
                    theme::focus_ring(ui.painter(), about_btn.rect, CornerRadius::same(theme::radius::SM as u8));
                }
                #[cfg(test)]
                { test_probe::GEOMETRY.lock().about_btn_rect = about_btn.rect; }
                if about_btn.on_hover_text("About AkiFX").clicked() {
                    let current = ui
                        .memory(|m| m.data.get_temp::<bool>(about_id()).unwrap_or(false));
                    ui.memory_mut(|m| m.data.insert_temp(about_id(), !current));
                }

                ui.add_space(sc(10.0));

                // UI zoom cycle button: AUTO (system scale) -> 60 -> ... -> 200
                let z = *state.params.ui_zoom.lock();
                let zoom_label = if z <= 0.01 {
                    "AUTO".to_owned()
                } else {
                    format!("{:.0}%", z * 100.0)
                };
                let zoom_btn = ui.add(
                    egui::Button::new(
                        RichText::new(zoom_label)
                            .font(theme::mono_medium(14.0))
                            .color(p.text_secondary),
                    )
                    .fill(theme::with_alpha(p.text_primary, 0.06))
                    .stroke(Stroke::new(1.0, p.border))
                    .min_size(Vec2::new(zoom_w, sc(28.0))),
                );
                if zoom_btn.has_focus() {
                    theme::focus_ring(ui.painter(), zoom_btn.rect, CornerRadius::same(theme::radius::SM as u8));
                }
                #[cfg(test)]
                { test_probe::GEOMETRY.lock().zoom_rect = zoom_btn.rect; }
                if zoom_btn
                    .on_hover_text("UI zoom \u{2014} click to cycle AUTO/60\u{2013}200% (AUTO follows the system display scale)")
                    .clicked()
                {
                    *state.params.ui_zoom.lock() = zoom_step(z, 1);
                    ui.ctx().request_repaint();
                }
            });
        });
    };

    #[cfg(test)]
    {
        let mut g = test_probe::GEOMETRY.lock();
        g.footer_scrollable = plan.overflows;
        g.footer_plan = plan;
    }
    if plan.overflows {
        // Fallback for extreme zoom: horizontally scrollable footer with a
        // visible bar so every control (GLOBAL BYPASS, gain, meters, About,
        // zoom) remains reachable.
        let inner_w = plan.content_w;
        egui::ScrollArea::horizontal()
            .id_salt("akifx_footer_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_min_width(inner_w);
                draw_footer(ui, plan);
            });
    } else {
        draw_footer(ui, plan);
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    #![allow(unused_imports)]
    use super::*;
    use crate::modules::gain::GainParams;
    use nih_plug::prelude::Params;

    /// ordered_entries with identity permutation returns entries in insertion order.
    #[test]
    fn ordered_entries_identity() {
        let params = AkiFxParams::default();
        let chain = crate::create_default_chain(&params);
        let entries = state::build_ui_entries(&params, chain.modules());
        let identity: Vec<usize> = (0..11).collect();

        let ordered = ordered_entries(&entries, &identity);
        assert_eq!(ordered.len(), 11);
        for (i, entry) in ordered.iter().enumerate() {
            assert_eq!(entry.name, entries[i].name);
        }
    }

    /// ordered_entries with a custom permutation reorders correctly.
    #[test]
    fn ordered_entries_custom_permutation() {
        let params = AkiFxParams::default();
        let chain = crate::create_default_chain(&params);
        let entries = state::build_ui_entries(&params, chain.modules());
        // Reverse order: last module first.
        let reversed: Vec<usize> = (0..11).rev().collect();

        let ordered = ordered_entries(&entries, &reversed);
        assert_eq!(ordered.len(), 11);
        assert_eq!(ordered[0].name, "Safety Limiter");
        assert_eq!(ordered[10].name, "Sine Generator");
    }

    /// ordered_entries filters out-of-range indices silently.
    #[test]
    fn ordered_entries_filters_invalid_indices() {
        let params = AkiFxParams::default();
        let chain = crate::create_default_chain(&params);
        let entries = state::build_ui_entries(&params, chain.modules());
        let order_with_gaps = vec![0, 99, 1, 200, 2];

        let ordered = ordered_entries(&entries, &order_with_gaps);
        assert_eq!(ordered.len(), 3);
        assert_eq!(ordered[0].name, "Sine Generator");
        assert_eq!(ordered[1].name, "Soft Vacuum");
        assert_eq!(ordered[2].name, "Crisp");
    }

    // ── position_of_module tests ────────────────────────────────────────

    /// Identity order: position_of_module(i) == i for all i.
    #[test]
    fn position_of_module_identity() {
        let order: Vec<usize> = (0..11).collect();
        for i in 0..11 {
            assert_eq!(
                position_of_module(&order, i),
                Some(i),
                "identity order: module {i} should be at position {i}"
            );
        }
    }

    /// Custom permutation maps correctly.
    #[test]
    fn position_of_module_custom_permutation() {
        // order[0]=10, order[1]=9, ..., order[10]=0  (reversed)
        let order: Vec<usize> = (0..11).rev().collect();
        // Module 10 is at position 0
        assert_eq!(position_of_module(&order, 10), Some(0));
        // Module 0 is at position 10
        assert_eq!(position_of_module(&order, 0), Some(10));
        // Module 5 is at position 5 (center stays)
        assert_eq!(position_of_module(&order, 5), Some(5));
    }

    /// Non-contiguous permutation with a gap.
    #[test]
    fn position_of_module_sparse_permutation() {
        let order = vec![5, 0, 8, 3];
        assert_eq!(position_of_module(&order, 5), Some(0));
        assert_eq!(position_of_module(&order, 0), Some(1));
        assert_eq!(position_of_module(&order, 8), Some(2));
        assert_eq!(position_of_module(&order, 3), Some(3));
    }

    /// Module index not in order → None.
    #[test]
    fn position_of_module_not_found() {
        let order: Vec<usize> = (0..11).collect();
        assert_eq!(position_of_module(&order, 99), None);
    }

    // ── Selection semantics tests ──────────────────────────────────────
    //
    // These test that `EditorState.selected` stores MODULE INDEX (not
    // position), and that after a reorder the selected module identity
    // is preserved.

    /// After reorder, selected module identity is preserved.
    ///
    /// Simulates: select module 9 ("Gain"), then reverse the order.
    /// selected should still point at module 9 (now at position 1).
    #[test]
    fn selected_preserves_module_identity_after_reorder() {
        let params = AkiFxParams::default();
        let chain = crate::create_default_chain(&params);
        let entries = state::build_ui_entries(&params, chain.modules());

        // selected = module index 9 (Gain)
        let selected_module: usize = 9;
        let order_after_reorder: Vec<usize> = (0..11).rev().collect();

        // Resolve the selected entry via module index
        let entry = &entries[selected_module];
        assert_eq!(entry.name, "Gain");

        // Find position in the new order
        let pos = position_of_module(&order_after_reorder, selected_module)
            .expect("module 9 must be in order");
        let visual = ordered_entries(&entries, &order_after_reorder);
        assert_eq!(visual[pos].name, "Gain");
    }

    /// selected=0 always points at the first module, regardless of order.
    #[test]
    fn selected_zero_follows_module_not_position() {
        let params = AkiFxParams::default();
        let chain = crate::create_default_chain(&params);
        let entries = state::build_ui_entries(&params, chain.modules());

        // Reversed order: module 10 (Safety Limiter) is at position 0
        let reversed: Vec<usize> = (0..11).rev().collect();
        let selected_module: usize = 0; // Sine Generator

        let pos = position_of_module(&reversed, selected_module).unwrap();
        let visual = ordered_entries(&entries, &reversed);
        // Position 0 in visual is Safety Limiter; Sine Generator is at position 10
        assert_eq!(visual[pos].name, "Sine Generator");
        assert_eq!(pos, 10);
    }

    /// BUG REPRODUCTION: selected as position (old code) points at wrong
    /// module after reorder; selected as module index (new code) is correct.
    #[test]
    fn selected_as_position_fails_after_reorder() {
        let params = AkiFxParams::default();
        let chain = crate::create_default_chain(&params);
        let entries = state::build_ui_entries(&params, chain.modules());

        // Before reorder: identity order, user clicks position 9 → Gain
        let identity: Vec<usize> = (0..11).collect();
        let visual_before = ordered_entries(&entries, &identity);
        assert_eq!(visual_before[9].name, "Gain");

        // OLD (buggy) semantics: selected = 9 (position)
        let selected_position: usize = 9;

        // After reorder: reversed. Position 9 is now module 1 (Soft Vacuum)
        let reversed: Vec<usize> = (0..11).rev().collect();
        let visual_after = ordered_entries(&entries, &reversed);

        // BUG: position 9 in reversed order ≠ Gain
        assert_ne!(
            visual_after[selected_position].name, "Gain",
            "position-based selection breaks after reorder"
        );

        // NEW (correct) semantics: selected = 9 (module index)
        let selected_module: usize = 9;
        let pos = position_of_module(&reversed, selected_module).unwrap();
        assert_eq!(
            visual_after[pos].name, "Gain",
            "module-index-based selection survives reorder"
        );
    }

    /// Param panel resolution: given module_idx + order, find the right entry.
    #[test]
    fn param_panel_resolves_selected_module_by_index() {
        let params = AkiFxParams::default();
        let chain = crate::create_default_chain(&params);
        let entries = state::build_ui_entries(&params, chain.modules());
        let order: Vec<usize> = (0..11).rev().collect();

        // Select module 9 (Gain) - stored as module_idx, not position
        let selected_module: usize = 9;
        let pos = position_of_module(&order, selected_module)
            .expect("module 9 must be in order");
        let visual = ordered_entries(&entries, &order);
        let entry = visual.get(pos).expect("position must be valid");

        assert_eq!(entry.name, "Gain");
    }

    /// Param panel: absent module_idx falls back safely (None path).
    #[test]
    fn param_panel_handles_absent_module_gracefully() {
        let params = AkiFxParams::default();
        let chain = crate::create_default_chain(&params);
        let _entries = state::build_ui_entries(&params, chain.modules());
        let order: Vec<usize> = (0..11).collect();

        // Module 99 doesn't exist
        let result = position_of_module(&order, 99);
        assert!(result.is_none(), "absent module should return None");
    }

    #[test]
    fn humanize_name_snake_case() {
        assert_eq!(humanize_name("sine_level"), "Sine Level");
        assert_eq!(humanize_name("pms_gain"), "Pms Gain");
        assert_eq!(humanize_name("mix"), "Mix");
        assert_eq!(humanize_name(""), "");
        assert_eq!(humanize_name("num_overlaps"), "Num Overlaps");
    }

    /// Param iteration over GainParams yields at least one visible parameter.
    #[test]
    fn param_panel_handles_gain_params_map() {
        let params = Arc::new(GainParams::new(0.0));
        let dyn_params: &dyn Params = params.as_ref();

        let mut count = 0;
        for (_name, param_ptr, _nesting) in dyn_params.param_map() {
            let flags = unsafe { param_ptr.flags() };
            if flags.contains(ParamFlags::HIDE_IN_GENERIC_UI) {
                continue;
            }
            count += 1;

            match param_ptr {
                ParamPtr::FloatParam(_)
                | ParamPtr::IntParam(_)
                | ParamPtr::BoolParam(_)
                | ParamPtr::EnumParam(_) => {}
            }
        }

        assert!(
            count > 0,
            "GainParams should expose at least one parameter via param_map()"
        );
    }

    // ── T7: next_rack_position tests ────────────────────────────────────

    #[test]
    fn next_rack_position_up_clamps_at_zero() {
        assert_eq!(next_rack_position(0, 21, egui::Key::ArrowUp), 0);
    }

    #[test]
    fn next_rack_position_down_increments() {
        assert_eq!(next_rack_position(0, 21, egui::Key::ArrowDown), 1);
    }

    #[test]
    fn next_rack_position_down_clamps_at_end() {
        assert_eq!(next_rack_position(20, 21, egui::Key::ArrowDown), 20);
    }

    #[test]
    fn next_rack_position_up_decrements() {
        assert_eq!(next_rack_position(10, 21, egui::Key::ArrowUp), 9);
    }

    #[test]
    fn next_rack_position_page_up_clamps_at_zero() {
        assert_eq!(next_rack_position(0, 21, egui::Key::PageUp), 0);
    }

    #[test]
    fn next_rack_position_page_down_jumps() {
        assert_eq!(next_rack_position(15, 21, egui::Key::PageDown), 20);
    }

    #[test]
    fn next_rack_position_page_up_jumps() {
        assert_eq!(next_rack_position(10, 21, egui::Key::PageUp), 0);
    }

    #[test]
    fn next_rack_position_page_down_clamps_at_end() {
        assert_eq!(next_rack_position(10, 21, egui::Key::PageDown), 20);
    }

    #[test]
    fn next_rack_position_home_goes_to_zero() {
        assert_eq!(next_rack_position(10, 21, egui::Key::Home), 0);
    }

    #[test]
    fn next_rack_position_end_goes_to_last() {
        assert_eq!(next_rack_position(10, 21, egui::Key::End), 20);
    }

    #[test]
    fn next_rack_position_empty_count_returns_zero() {
        assert_eq!(next_rack_position(0, 0, egui::Key::ArrowDown), 0);
    }

    #[test]
    fn next_rack_position_unknown_key_returns_cur() {
        assert_eq!(next_rack_position(5, 21, egui::Key::A), 5);
    }

    // ── T8: param_group_label tests ──────────────────────────────────────

    #[test]
    fn param_group_label_global_prefix() {
        assert_eq!(param_group_label("global_makeup"), "global");
    }

    #[test]
    fn param_group_label_threshold_prefix() {
        assert_eq!(param_group_label("threshold_knee"), "threshold");
    }

    #[test]
    fn param_group_label_no_underscore() {
        assert_eq!(param_group_label("gain"), "gain");
    }

    #[test]
    fn param_group_label_empty_string() {
        assert_eq!(param_group_label(""), "");
    }

    // ── zoom_step tests ───────────────────────────────────────────────

    #[test]
    fn zoom_step_in_from_1x() {
        assert!((zoom_step(1.0, 1) - 1.25).abs() < 1e-6);
    }

    #[test]
    fn zoom_step_out_from_1x() {
        assert!((zoom_step(1.0, -1) - 0.8).abs() < 1e-6);
    }

    #[test]
    fn zoom_step_in_past_max_wraps_into_auto() {
        assert!(zoom_step(2.0, 1).abs() < 1e-6);
    }

    #[test]
    fn zoom_step_out_past_min_wraps_into_auto() {
        assert!(zoom_step(0.6, -1).abs() < 1e-6);
    }

    #[test]
    fn zoom_step_auto_up_enters_list() {
        assert!((zoom_step(0.0, 1) - 0.6).abs() < 1e-6);
    }

    #[test]
    fn zoom_step_auto_down_stays_auto() {
        assert!(zoom_step(0.0, -1).abs() < 1e-6);
        assert!(zoom_step(0.0, 0).abs() < 1e-6);
    }

    #[test]
    fn zoom_step_unknown_cur_snaps_to_nearest() {
        // 0.9 is equidistant to 0.8 and 1.0; min_by picks 0.8 (first), so +1 → 1.0
        assert!((zoom_step(0.9, 1) - 1.0).abs() < 1e-6);
        // 1.1 is nearest to 1.0, so +1 → 1.25
        assert!((zoom_step(1.1, 1) - 1.25).abs() < 1e-6);
    }

    #[test]
    fn zoom_step_zero_direction_returns_cur() {
        assert!((zoom_step(1.0, 0) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn zoom_step_chains_in_and_out() {
        let v1 = zoom_step(1.0, 1); // 1.25
        let v2 = zoom_step(v1, 1);  // 1.5
        let v3 = zoom_step(v2, -1); // 1.25
        assert!((v1 - 1.25).abs() < 1e-6);
        assert!((v2 - 1.5).abs() < 1e-6);
        assert!((v3 - 1.25).abs() < 1e-6);
    }

    // ── Headless editor render harness (real render_editor on a mock host) ─

    use nih_plug::prelude::{GuiContext, ParamSetter, PluginApi, PluginState};

    struct MockGui;

    impl GuiContext for MockGui {
        fn plugin_api(&self) -> PluginApi {
            PluginApi::Standalone
        }
        fn request_resize(&self) -> bool {
            true
        }
        unsafe fn raw_begin_set_parameter(&self, _: ParamPtr) {}
        unsafe fn raw_set_parameter_normalized(&self, _: ParamPtr, _: f32) {}
        unsafe fn raw_end_set_parameter(&self, _: ParamPtr) {}
        fn get_state(&self) -> PluginState {
            PluginState {
                version: String::new(),
                params: Default::default(),
                fields: Default::default(),
            }
        }
        fn set_state(&self, _: PluginState) {}
    }

    struct UiHarness {
        ctx: egui::Context,
        params: Arc<AkiFxParams>,
        entries: Vec<ModuleUiEntry>,
        order: SharedOrder,
        time: f64,
        current_selected: usize,
        /// Shapes from the most recent frame (for paint assertions).
        last_shapes: Vec<egui::epaint::ClippedShape>,
        /// Optional constant peak amplitude written into the peak atomics
        /// each frame (to drive the meter in tests).
        peak_dbfs: Option<f32>,
    }

    impl UiHarness {
        fn new() -> Self {
            let params = Arc::new(AkiFxParams::default());
            let mut chain = crate::create_default_chain(&params);
            chain.initialize_all(44100.0, 512);
            let mut entries = state::build_ui_entries(&params, chain.modules());
            state::wire_bypass_flags(&mut entries, chain.modules());
            let order = chain.order().clone();
            let ctx = egui::Context::default();
            theme::load_test_fonts(&ctx);
            let mut h = Self {
                ctx,
                params,
                entries,
                order,
                time: 0.0,
                current_selected: 0,
                last_shapes: Vec::new(),
                peak_dbfs: None,
            };
            h.set_zoom(100);
            h
        }

        fn set_zoom(&mut self, pct: u32) {
            theme::set_font_zoom_pct(pct);
            theme::apply_text_styles(&self.ctx);
        }

        fn state(&mut self) -> EditorState {
            EditorState {
                params: self.params.clone(),
                entries: std::mem::take(&mut self.entries),
                order: self.order.clone(),
                selected: self.current_selected,
                peak_l: Arc::new(AtomicF32::new(0.0)),
                peak_r: Arc::new(AtomicF32::new(0.0)),
                spectrum_view: None,
                noise: None,
                meter_db_l: METER_MIN_DB,
                meter_db_r: METER_MIN_DB,
                clip_latched: false,
                active_preset: None,
            }
        }

        fn restore(&mut self, st: EditorState) {
            self.current_selected = st.selected;
            self.entries = st.entries;
            self.params = st.params;
        }

        fn frame(&mut self, w: f32, h: f32, events: Vec<egui::Event>, modifiers: egui::Modifiers) {
            self.time += 1.0 / 60.0;
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(w, h))),
                time: Some(self.time),
                predicted_dt: 1.0 / 60.0,
                events,
                modifiers,
                ..Default::default()
            };
            let gui = MockGui;
            let setter = ParamSetter::new(&gui);
            let mut st = self.state();
            if let Some(db) = self.peak_dbfs {
                let amp = nih_plug::util::db_to_gain(db);
                st.peak_l.store(amp, Ordering::Relaxed);
                st.peak_r.store(amp, Ordering::Relaxed);
                // Start the shown value at the peak so the first frame shows it.
                st.meter_db_l = db;
                st.meter_db_r = db;
            }
            // Mimic ResizableWindow::show exactly: a CentralPanel whose child
            // ui is re-rooted at the full clip rect (cursor starts at 0,0).
            let out = self.ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let ui_rect = ui.clip_rect();
                    let mut content_ui = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(ui_rect)
                            .layout(*ui.layout()),
                    );
                    render_editor(&mut content_ui, &setter, &mut st);
                });
            });
            self.last_shapes = out.shapes;
            self.restore(st);
        }

        fn geom(&self) -> test_probe::Geometry {
            test_probe::GEOMETRY.lock().clone()
        }

        /// One frame at the default 1280×800 window.
        fn tick(&mut self, events: Vec<egui::Event>, modifiers: egui::Modifiers) {
            self.frame(1280.0, 800.0, events, modifiers);
        }

        /// Module index currently selected in the (simulated) editor state.
        fn selected_module(&self) -> usize {
            self.current_selected
        }
    }

    // ── Serialized headless UI tests ─────────────────────────────────────

    static UI_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn ui_lock() -> std::sync::MutexGuard<'static, ()> {
        UI_LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn key_ev(key: egui::Key, pressed: bool) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    fn press_ev(pos: Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }
    }

    /// T13: at the minimum window 1040×680 the rack shows all 11 modules
    /// inside its viewport without needing to scroll.
    #[test]
    fn rack_fits_all_11_rows_at_min_size() {
        let _g = ui_lock();
        for (w, h) in [(1040.0, 680.0), (1280.0, 800.0)] {
            let mut u = UiHarness::new();
            u.set_zoom(100);
            test_probe::GEOMETRY.lock().reset();
            u.frame(w, h, vec![], egui::Modifiers::NONE);
            let g = u.geom();
            assert_eq!(g.row_rects.len(), 11, "all 11 rack rows must be laid out");
            assert!(
                !g.rack_scrollable,
                "11 rows should fit without scrolling at {w}x{h}"
            );
            assert!(
                g.rack_content_h <= g.rack_viewport_h + 1.0,
                "rack content {} must fit viewport {} at {w}x{h}",
                g.rack_content_h,
                g.rack_viewport_h
            );
            let last = *g.row_rects.last().unwrap();
            assert!(
                last.bottom() <= g.rack_viewport_rect.bottom() + 0.5,
                "last row bottom {} must be inside the rack viewport (bottom {})",
                last.bottom(),
                g.rack_viewport_rect.bottom()
            );
            assert!(
                last.bottom() <= g.footer_rect.top() + 0.5,
                "last row must sit above the footer"
            );
            assert_eq!(g.row_names.len(), 11, "every row painted its name");
        }
    }

    /// T13: at the minimum window the 11th row (Safety Limiter) can be
    /// clicked on its LED to toggle power (proving it is reachable, not just
    /// geometrically listed).
    #[test]
    fn last_row_led_is_clickable_at_min_size() {
        let _g = ui_lock();
        let mut u = UiHarness::new();
        u.set_zoom(100);
        test_probe::GEOMETRY.lock().reset();
        u.frame(1040.0, 680.0, vec![], egui::Modifiers::NONE);
        let g = u.geom();
        let row11 = g.row_rects[10];
        let led = Pos2::new(row11.left() + 15.0, row11.center().y);
        let before = u.entries[10].bypass.load(Ordering::Relaxed);
        u.frame(1040.0, 680.0, vec![egui::Event::PointerMoved(led)], egui::Modifiers::NONE);
        u.frame(1040.0, 680.0, vec![press_ev(led, true)], egui::Modifiers::NONE);
        u.frame(1040.0, 680.0, vec![press_ev(led, false)], egui::Modifiers::NONE);
        let after = u.entries[10].bypass.load(Ordering::Relaxed);
        assert_ne!(before, after, "clicking the 11th row LED must toggle its bypass");
        assert_eq!(
            *u.params.module_enabled.lock().last().unwrap(),
            !after,
            "persisted enabled state follows the toggle"
        );
    }

    /// T11: a plain click on the grip (no pointer travel) selects the row
    /// but must NOT reorder it; a press-and-drag past the threshold does
    /// reorder and persists to `module_order`.
    #[test]
    fn grip_click_does_not_reorder_but_drag_does() {
        let _g = ui_lock();
        let mut u = UiHarness::new();
        u.set_zoom(100);
        test_probe::GEOMETRY.lock().reset();
        u.frame(1280.0, 800.0, vec![], egui::Modifiers::NONE);
        let g = u.geom();
        let row2 = g.row_rects[1];
        // Grip zone starts 34 px into the row, 38 px wide.
        let grip_low = Pos2::new(row2.left() + 52.0, row2.center().y + 8.0);
        let order_before = u.order.lock().clone();

        // Press and release at the same point, with a sub-threshold 1 px
        // wiggle in between (like a slightly shaky click).
        u.tick(vec![egui::Event::PointerMoved(grip_low)], egui::Modifiers::NONE);
        u.tick(vec![press_ev(grip_low, true)], egui::Modifiers::NONE);
        u.tick(vec![egui::Event::PointerMoved(grip_low + Vec2::new(1.0, 0.0))], egui::Modifiers::NONE);
        u.tick(vec![egui::Event::PointerMoved(grip_low)], egui::Modifiers::NONE);
        u.tick(vec![press_ev(grip_low, false)], egui::Modifiers::NONE);
        // Let any pending drag state settle for a couple of frames.
        for _ in 0..3 {
            u.tick(vec![], egui::Modifiers::NONE);
        }
        assert_eq!(
            *u.order.lock(),
            order_before,
            "clicking the grip without passing the drag threshold must not reorder"
        );
        assert_eq!(
            *u.params.module_order.lock(),
            order_before,
            "a plain grip click must not persist a new module_order"
        );
        assert_eq!(
            u.selected_module(),
            1,
            "a grip click should select the clicked module (row 2 = module 1)"
        );

        // Now perform a real drag: move the 2nd row's grip down to the 5th
        // row's lower half (insert after it).
        let row5 = g.row_rects[4];
        let target = Pos2::new(grip_low.x, row5.center().y + 6.0);
        u.tick(vec![egui::Event::PointerMoved(grip_low)], egui::Modifiers::NONE);
        u.tick(vec![press_ev(grip_low, true)], egui::Modifiers::NONE);
        // Travel in steps past the threshold.
        for step in 1..=8 {
            let p = grip_low + (target - grip_low) * (step as f32 / 8.0);
            u.tick(vec![egui::Event::PointerMoved(p)], egui::Modifiers::NONE);
        }
        u.tick(vec![egui::Event::PointerMoved(target)], egui::Modifiers::NONE);
        u.tick(vec![press_ev(target, false)], egui::Modifiers::NONE);
        for _ in 0..3 {
            u.tick(vec![], egui::Modifiers::NONE);
        }
        let new_order = u.order.lock().clone();
        assert_ne!(new_order, order_before, "drag past threshold must reorder the chain");
        assert_eq!(
            *u.params.module_order.lock(),
            new_order,
            "drag reorder must persist to params.module_order"
        );
        // Module 1 (Soft Vacuum) moved down past several modules.
        let new_pos = new_order.iter().position(|&m| m == 1).unwrap();
        assert!(new_pos >= 4, "module 1 should have moved down, is at {new_pos}");
    }

    /// T15: title-bar PDC and row latency badges follow the live latency
    /// view (enabled modules only), not a snapshot taken at editor creation.
    #[test]
    fn pdc_and_badges_follow_live_latencies() {
        let _g = ui_lock();
        let mut u = UiHarness::new();
        u.set_zoom(100);
        test_probe::GEOMETRY.lock().reset();
        u.frame(1280.0, 800.0, vec![], egui::Modifiers::NONE);
        let g = u.geom();
        // All modules bypassed by default → PDC 0. Badges still show each
        // module's own latency (what it would add when enabled): SC window
        // 2048, SG/FS 2048, Soft Vacuum 5.
        assert_eq!(g.pdc_text, "PDC 0 smp");
        assert_eq!(
            g.badge_texts,
            vec![
                "5 smp".to_owned(),
                "2048 smp".to_owned(),
                "2048 smp".to_owned(),
                "2048 smp".to_owned()
            ],
            "default badges: {:?}",
            g.badge_texts
        );

        // Enable SG (3), FS (4), SC (5), Soft Vacuum (1) → 2048*3 + 5.
        for i in [1, 3, 4, 5] {
            u.entries[i].bypass.store(false, Ordering::Relaxed);
        }
        u.frame(1280.0, 800.0, vec![], egui::Modifiers::NONE);
        let g = u.geom();
        assert_eq!(g.pdc_text, "PDC 6149 smp");
        assert!(g.badge_texts.contains(&"2048 smp".to_owned()));
        assert!(g.badge_texts.contains(&"5 smp".to_owned()));

        // Enable every module: still 6149 (rest have 0 latency), and every
        // latency-bearing badge shows its own module's value.
        for e in u.entries.iter() {
            e.bypass.store(false, Ordering::Relaxed);
        }
        u.frame(1280.0, 800.0, vec![], egui::Modifiers::NONE);
        assert_eq!(u.geom().pdc_text, "PDC 6149 smp");

        // Simulate the SC window-size change at runtime: the audio thread
        // (process) republishes the shared latency slots; the badge and the
        // title-bar PDC must follow on the very next frame.
        u.entries[5].latency[5].store(4096, Ordering::Relaxed);
        u.tick(vec![], egui::Modifiers::NONE);
        let g = u.geom();
        assert_eq!(g.pdc_text, "PDC 8197 smp", "4096 + 2048 + 2048 + 5");
        assert!(g.badge_texts.contains(&"4096 smp".to_owned()));

        // Bypassing SC drops its latency from the title-bar PDC at once.
        u.entries[5].bypass.store(true, Ordering::Relaxed);
        u.frame(1280.0, 800.0, vec![], egui::Modifiers::NONE);
        assert_eq!(u.geom().pdc_text, "PDC 4101 smp", "2048 + 2048 + 5");
    }

    /// T17: the About window is shown centered, closes via its Close button
    /// and re-opens from the footer About button.
    #[test]
    fn about_window_opens_centered_and_closes() {
        let _g = ui_lock();
        let mut u = UiHarness::new();
        u.set_zoom(100);
        test_probe::GEOMETRY.lock().reset();
        u.frame(1280.0, 800.0, vec![], egui::Modifiers::NONE);
        let about_btn = u.geom().about_btn_rect;
        assert!(about_btn.width() > 0.0, "About button rect recorded");

        // Click About.
        u.tick(vec![egui::Event::PointerMoved(about_btn.center())], egui::Modifiers::NONE);
        u.tick(vec![press_ev(about_btn.center(), true)], egui::Modifiers::NONE);
        u.tick(vec![press_ev(about_btn.center(), false)], egui::Modifiers::NONE);
        u.tick(vec![], egui::Modifiers::NONE);
        let g = u.geom();
        assert!(g.about_visible, "About window must open after clicking About");
        let center = g.about_rect.center();
        assert!(
            (center.x - 640.0).abs() < 40.0 && (center.y - 400.0).abs() < 60.0,
            "About should be centered, got center {center:?} (rect {:?})",
            g.about_rect
        );
        let close = g.about_close_rect;
        assert!(close.width() > 0.0, "Close button rect recorded");

        // Opaque About fill (alpha 255) — no see-through of the editor.
        let about_bg = theme::mix(pal().surface_1, Color32::WHITE, 0.6);
        assert_eq!(about_bg.a(), 255, "About background must be fully opaque");

        // Close via the in-window Close button (let the window settle a frame
        // so its widget rects are hit-testable first).
        for _ in 0..2 {
            u.tick(vec![], egui::Modifiers::NONE);
        }
        u.tick(vec![egui::Event::PointerMoved(close.center())], egui::Modifiers::NONE);
        u.tick(vec![press_ev(close.center(), true)], egui::Modifiers::NONE);
        u.tick(vec![press_ev(close.center(), false)], egui::Modifiers::NONE);
        u.tick(vec![], egui::Modifiers::NONE);
        assert!(!u.geom().about_visible, "Close button must close the About window");

        // Re-open from the footer About button.
        u.tick(vec![egui::Event::PointerMoved(about_btn.center())], egui::Modifiers::NONE);
        u.tick(vec![press_ev(about_btn.center(), true)], egui::Modifiers::NONE);
        u.tick(vec![press_ev(about_btn.center(), false)], egui::Modifiers::NONE);
        u.tick(vec![], egui::Modifiers::NONE);
        assert!(u.geom().about_visible, "About re-opens after closing");
    }

    /// T19: at default 1280×800 (and 125%) the longest module name is shown
    /// in full — no ellipsis truncation — next to its latency badge.
    #[test]
    fn longest_module_name_is_not_truncated() {
        let _g = ui_lock();
        for z in [100u32, 125] {
            let mut u = UiHarness::new();
            u.set_zoom(z);
            // Enable SC so its 2048 badge (the widest) is painted too.
            u.entries[5].bypass.store(false, Ordering::Relaxed);
            test_probe::GEOMETRY.lock().reset();
            u.frame(1280.0, 800.0, vec![], egui::Modifiers::NONE);
            let g = u.geom();
            for (i, name) in g.row_names.iter().enumerate() {
                assert!(
                    !name.contains('\u{2026}'),
                    "row {i} name was truncated at {z}%: {name:?} (all: {:?})",
                    g.row_names
                );
                assert_eq!(name, crate::MODULE_NAMES[i], "row {i} shows full module name");
            }
            assert!(g.badge_texts.contains(&"2048 smp".to_owned()));
        }
    }

    /// T12: at zoom levels 100/125/150% the footer stays inside the window
    /// and fits its controls (GLOBAL BYPASS pill, gain, meters, zoom, About)
    /// without clipping; at 200% it falls back to a visible horizontal scroll
    /// rather than silently cutting controls off.
    #[test]
    fn footer_fits_or_scrolls_visibly_at_each_zoom() {
        let _g = ui_lock();
        for z in [100u32, 125, 150] {
            let mut u = UiHarness::new();
            u.set_zoom(z);
            test_probe::GEOMETRY.lock().reset();
            u.frame(1280.0, 800.0, vec![], egui::Modifiers::NONE);
            let g = u.geom();
            assert!(
                (g.footer_rect.bottom() - 800.0).abs() <= 1.0,
                "footer must end at the window bottom at {z}%: {:?}",
                g.footer_rect
            );
            assert!(!g.footer_scrollable, "footer must fit at {z}% without scroll");
            let plan = g.footer_plan;
            // GLOBAL BYPASS pill is wide enough for its label.
            let label = "GLOBAL BYPASS \u{00b7} OFF";
            let need = text_width_for_test(&u, label, theme::mono_medium(14.0));
            assert!(
                plan.bypass_w >= need,
                "bypass pill {} narrower than label {need} at {z}%",
                plan.bypass_w
            );
            // Bypass, zoom and About controls are all inside the window.
            for (name, r) in [
                ("bypass", g.bypass_rect),
                ("zoom", g.zoom_rect),
                ("about", g.about_btn_rect),
            ] {
                assert!(
                    r.left() >= 0.0 && r.right() <= 1280.0 + 0.5,
                    "{name} control {r:?} outside the window at {z}%"
                );
            }
        }
        // 200%: must not silently clip — horizontal scroll fallback.
        let mut u = UiHarness::new();
        u.set_zoom(200);
        test_probe::GEOMETRY.lock().reset();
        u.frame(1280.0, 800.0, vec![], egui::Modifiers::NONE);
        let g = u.geom();
        assert!(
            g.footer_scrollable,
            "at 200% the footer overflows and must fall back to a visible scroll bar"
        );
        assert!(
            (g.footer_rect.bottom() - 800.0).abs() <= 1.0,
            "footer stays inside the window at 200%"
        );
    }

    /// T20 (a11y): Tab moves keyboard focus to rack controls which paint a
    /// focus ring (focused_row recorded), and Enter/Space activates the
    /// focused LED (toggling bypass) without a mouse.
    #[test]
    fn keyboard_tab_focuses_rack_and_enter_toggles_led() {
        let _g = ui_lock();
        let mut u = UiHarness::new();
        u.set_zoom(100);
        test_probe::GEOMETRY.lock().reset();
        u.frame(1280.0, 800.0, vec![], egui::Modifiers::NONE);
        assert_eq!(u.geom().focused_row, None, "nothing focused initially");
        let mut focused = None;
        for _ in 0..12 {
            u.tick(vec![key_ev(egui::Key::Tab, true)], egui::Modifiers::NONE);
            u.tick(vec![key_ev(egui::Key::Tab, false)], egui::Modifiers::NONE);
            if let Some(r) = u.geom().focused_row {
                focused = Some(r);
                break;
            }
        }
        let row = focused.expect("Tab must focus some rack row control");
        // Which widget of that row is focused: the LED toggles bypass on
        // Enter/Space; the selection strip or grip select the row.
        let sel_before = u.params.module_enabled.lock().clone();
        let order_before = u.order.lock().clone();
        u.tick(vec![key_ev(egui::Key::Space, true)], egui::Modifiers::NONE);
        u.tick(vec![key_ev(egui::Key::Space, false)], egui::Modifiers::NONE);
        let sel_after = u.params.module_enabled.lock().clone();
        if sel_after != sel_before {
            assert_eq!(*u.order.lock(), order_before, "Space must never reorder");
        }
        // Continue tabbing: within a full pass we must reach a focused LED
        // and Space must toggle some module's bypass.
        let mut toggled = sel_after != sel_before;
        for _ in 0..60 {
            u.tick(vec![key_ev(egui::Key::Tab, true)], egui::Modifiers::NONE);
            u.tick(vec![key_ev(egui::Key::Tab, false)], egui::Modifiers::NONE);
            let before = u.params.module_enabled.lock().clone();
            u.tick(vec![key_ev(egui::Key::Enter, true)], egui::Modifiers::NONE);
            u.tick(vec![key_ev(egui::Key::Enter, false)], egui::Modifiers::NONE);
            let after = u.params.module_enabled.lock().clone();
            if after != before {
                toggled = true;
                break;
            }
        }
        assert!(toggled, "keyboard activation (Space/Enter) must toggle a module LED");
        let _ = row;
    }

    /// T12: at every zoom the rack rows keep at least their readable floor;
    /// when the window cannot fit 11 rows at that zoom the list scrolls with
    /// a visible bar instead of clipping.
    #[test]
    fn rack_rows_never_clip_at_high_zoom() {
        let _g = ui_lock();
        let mut u = UiHarness::new();
        u.set_zoom(200);
        test_probe::GEOMETRY.lock().reset();
        u.frame(1280.0, 800.0, vec![], egui::Modifiers::NONE);
        let g = u.geom();
        assert!(g.rack_scrollable, "200% at 1280x800 must scroll the rack");
        assert_eq!(g.row_rects.len(), 11);
        // Row floor at 200% is 24*2 = 48 pt.
        for (i, r) in g.row_rects.iter().enumerate() {
            assert!(
                r.height() >= 47.5,
                "row {i} height {} below readable floor at 200%",
                r.height()
            );
        }
    }

    // ── Visual regression tests (the review's 4 issues) ────────────────

    fn close(a: Color32, b: Color32) -> bool {
        (a.r() as i32 - b.r() as i32).abs() <= 2
            && (a.g() as i32 - b.g() as i32).abs() <= 2
            && (a.b() as i32 - b.b() as i32).abs() <= 2
            && (a.a() as i32 - b.a() as i32).abs() <= 2
    }

    /// Flatten nested shape lists into leaves.
    fn flatten_shapes(shapes: &[egui::epaint::ClippedShape]) -> Vec<egui::epaint::Shape> {
        fn rec(shape: &egui::epaint::Shape, out: &mut Vec<egui::epaint::Shape>) {
            match shape {
                egui::epaint::Shape::Vec(v) => {
                    for s in v {
                        rec(s, out);
                    }
                }
                other => out.push(other.clone()),
            }
        }
        let mut out = Vec::new();
        for cs in shapes {
            rec(&cs.shape, &mut out);
        }
        out
    }

    /// Visual issue 1: the meter's 0 dB reference must be actually visible —
    /// a readable "0" label inside the meter rect (not a clipped 40% wash)
    /// and a double-stroked tick at the 0 dB x position.
    #[test]
    fn meter_zero_db_reference_is_visible_and_inside_meter_rect() {
        let _g = ui_lock();
        let mut u = UiHarness::new();
        u.set_zoom(100);
        test_probe::GEOMETRY.lock().reset();
        u.tick(vec![], egui::Modifiers::NONE);
        let g = u.geom();
        // Label rect must lie fully inside the meter rect (never clipped).
        assert!(
            g.meter_label_rect.width() > 0.0 && g.meter_label_rect.height() > 0.0,
            "0 dB label was not laid out"
        );
        assert!(
            g.meter_rect.contains_rect(g.meter_label_rect),
            "0 dB label {:?} must be fully inside meter rect {:?}",
            g.meter_label_rect,
            g.meter_rect
        );
        // Label glyph height must be a real readable size (>= 8pt tall box
        // for a 10pt mono "0" at 100%).
        assert!(
            g.meter_label_rect.height() >= 10.0,
            "0 dB label too small: {:?}",
            g.meter_label_rect
        );
        // The label is painted with full-opacity primary text and a "0"
        // galley near the zero x.
        let shapes = flatten_shapes(&u.last_shapes);
        let zero_text = shapes.iter().any(|sh| match sh {
            egui::epaint::Shape::Text(t) => {
                let txt = t.galley.text();
                txt == "0"
                    && t.fallback_color == pal().text_primary
                    && (t.pos.x + t.galley.size().x * 0.5 - g.meter_zero_x).abs() < 6.0
                    && g.meter_rect.contains(t.pos)
            }
            _ => false,
        });
        assert!(zero_text, "full-opacity 0 dB '0' text must be painted inside the meter");
        // A double-stroked tick at zero_x: at least two vertical line-ish
        // shapes (dark outer + light core) around the 0 dB column.
        let tick_lines: Vec<_> = shapes
            .iter()
            .filter_map(|sh| match sh {
                egui::epaint::Shape::Rect(r) => {
                    let is_thin_vertical = r.rect.width() <= 3.0
                        && r.rect.height() >= 20.0
                        && (r.rect.center().x - g.meter_zero_x).abs() <= 2.0;
                    if is_thin_vertical {
                        Some((r.fill, r.rect))
                    } else {
                        None
                    }
                }
                egui::epaint::Shape::LineSegment { points, stroke } => {
                    let vertical = (points[0].x - points[1].x).abs() <= 1.0
                        && (points[0].x - g.meter_zero_x).abs() <= 2.0
                        && stroke.width >= 1.0;
                    if vertical {
                        Some((stroke.color, Rect::from_two_pos(points[0], points[1])))
                    } else {
                        None
                    }
                }
                _ => None,
            })
            .collect();
        assert!(
            tick_lines.len() >= 2,
            "0 dB tick needs a dark outer + light inner stroke, found {}",
            tick_lines.len()
        );
        let has_dark = tick_lines.iter().any(|(c, _)| *c == pal().text_primary);
        let has_light = tick_lines.iter().any(|(c, _)| *c == pal().surface_1);
        assert!(has_dark && has_light, "tick must pair primary outer with light inner: {:?}", tick_lines);
    }

    /// Visual issue 2: at silence the meter shows an EMPTY trough — no
    /// full-width dark fill. The trough color is the light rail, not the
    /// old dark surface_contrast.
    #[test]
    fn meter_silent_is_empty_trough_not_solid_fill() {
        let _g = ui_lock();
        let mut u = UiHarness::new();
        u.set_zoom(100);
        test_probe::GEOMETRY.lock().reset();
        u.tick(vec![], egui::Modifiers::NONE);
        let g = u.geom();
        let shapes = flatten_shapes(&u.last_shapes);
        let trough = theme::rail_trough();
        for (i, bar) in g.meter_bar_rects.iter().enumerate() {
            assert!(bar.width() > 50.0, "meter bar {i} laid out");
            // No filled rect inside the bar area may use the dark contrast
            // fill or the accent/hot fill while silent.
            for sh in &shapes {
                if let egui::epaint::Shape::Rect(r) = sh {
                    let overlaps = r.rect.intersects(bar.shrink(1.0));
                    if overlaps && r.rect.width() > 4.0 && r.rect.height() > 3.0 {
                        assert!(
                            !close(r.fill, pal().surface_contrast),
                            "silent meter bar {i} still painted dark surface_contrast fill {:?}",
                            r.fill
                        );
                        assert!(
                            !close(r.fill, pal().accent),
                            "silent meter bar {i} painted accent fill {:?}",
                            r.fill
                        );
                        assert!(
                            !close(r.fill, theme::meter_hot()),
                            "silent meter bar {i} painted hot fill {:?}",
                            r.fill
                        );
                    }
                }
            }
            // The trough itself is painted in the light rail color.
            let trough_painted = shapes.iter().any(|sh| match sh {
                egui::epaint::Shape::Rect(r) => {
                    close(r.fill, trough) && r.rect.contains_rect(*bar)
                }
                _ => false,
            });
            assert!(
                trough_painted,
                "silent meter bar {i} must paint the light rail trough {trough:?}"
            );
        }
    }

    /// Visual issue 2 (cont.): with a real signal below 0 dB the meter paints
    /// an accent fill whose width follows the level (partial), and above
    /// 0 dB the over-0 region uses the deepened hot red.
    #[test]
    fn meter_fill_tracks_level_and_is_distinct_from_trough() {
        let _g = ui_lock();
        let mut u = UiHarness::new();
        u.set_zoom(100);
        // Feed a -6 dB peak: level sits between -60 and 0.
        u.peak_dbfs = Some(-6.0);
        test_probe::GEOMETRY.lock().reset();
        u.tick(vec![], egui::Modifiers::NONE);
        let g = u.geom();
        let shapes = flatten_shapes(&u.last_shapes);
        let bar0 = g.meter_bar_rects[0];
        let accent_fills: Vec<&egui::epaint::RectShape> = shapes
            .iter()
            .filter_map(|sh| match sh {
                egui::epaint::Shape::Rect(r)
                    if close(r.fill, pal().accent)
                        && r.rect.intersects(bar0)
                        && r.rect.width() > 4.0 =>
                {
                    Some(r)
                }
                _ => None,
            })
            .collect();
        assert!(
            !accent_fills.is_empty(),
            "-6 dB signal must paint an accent fill inside the meter bar"
        );
        let w = accent_fills.iter().map(|r| r.rect.width()).fold(0.0, f32::max);
        // -6 dB on a -60..+6 scale is (54/66)=81.8% of the bar; must be
        // strictly partial (not full width).
        assert!(
            w > bar0.width() * 0.5 && w < bar0.width() * 0.95,
            "-6 dB fill width {w} should be ~82% of bar width {}",
            bar0.width()
        );
        // No hot fill below 0 dB.
        assert!(
            !shapes.iter().any(|sh| match sh {
                egui::epaint::Shape::Rect(r) => close(r.fill, theme::meter_hot()) && r.rect.intersects(bar0),
                _ => false,
            }),
            "no hot red fill below 0 dB"
        );
    }

    /// Visual issue 3 + 4: the master-gain slider is a dB parameter stored
    /// as linear gain; its fill must grow from the 0 dB neutral anchor
    /// (normalized 0.5 for ±30 dB), NOT from the left edge. Also the empty
    /// trough must be visible (rail_trough, with outline), not a 0.08 wash.
    #[test]
    fn db_slider_fills_from_neutral_and_has_visible_trough() {
        let _g = ui_lock();
        let mut u = UiHarness::new();
        u.set_zoom(100);
        test_probe::GEOMETRY.lock().reset();
        u.tick(vec![], egui::Modifiers::NONE);
        let g = u.geom();
        let shapes = flatten_shapes(&u.last_shapes);
        // Locate the footer gain slider by its trough rect: the rail_trough
        // filled rounded rect inside the footer rect, left of the meter.
        let trough = theme::rail_trough();
        let gain_rail = shapes
            .iter()
            .filter_map(|sh| match sh {
                egui::epaint::Shape::Rect(r) => {
                    let in_footer = g.footer_rect.contains(r.rect.center());
                    let is_rail = close(r.fill, trough)
                        && r.rect.width() > 80.0
                        && r.rect.width() < g.footer_rect.width() * 0.3
                        && r.rect.height() <= 10.0
                        && r.rect.right() < g.meter_rect.left();
                    (in_footer && is_rail).then_some(r.rect)
                }
                _ => None,
            })
            .max_by(|a, b| a.width().partial_cmp(&b.width()).unwrap());
        let rail = gain_rail.expect("footer gain rail must be painted in rail_trough");
        // At 0.00 dB (default) the fill should be zero width around the
        // centre — no half-width bar from the left. Look for accent-filled
        // rounded rects inside the gain rail.
        let fills: Vec<Rect> = shapes
            .iter()
            .filter_map(|sh| match sh {
                egui::epaint::Shape::Rect(r)
                    if close(r.fill, pal().accent)
                        && rail.intersects(r.rect)
                        && r.rect.height() <= 10.0 =>
                {
                    Some(r.rect)
                }
                _ => None,
            })
            .collect();
        let messy = fills
            .iter()
            .any(|f| f.left() < rail.left() + 2.0 && f.width() > rail.width() * 0.2);
        assert!(
            !messy,
            "at 0 dB the gain slider must not paint a left-anchored half bar: fills {:?} rail {:?}",
            fills, rail
        );
        // Neutral anchor formula: ±30 dB linear-gain range puts unity at 0.5.
        let gain_min = nih_plug::util::db_to_gain(-30.0);
        let gain_max = nih_plug::util::db_to_gain(30.0);
        let range = nih_plug::prelude::FloatRange::Skewed {
            min: gain_min,
            max: gain_max,
            factor: nih_plug::prelude::FloatRange::gain_skew_factor(-30.0, 30.0),
        };
        let anchor = widgets::neutral_anchor(range.unnormalize(0.0), range.unnormalize(1.0), " dB", |p| {
            range.normalize(p)
        });
        assert!(
            (anchor.unwrap_or(-1.0) - 0.5).abs() < 0.01,
            "±30 dB gain neutral anchor must be at 0.5, got {anchor:?}"
        );
    }

    /// Visual issue 4: the About button and zoom button must sit clear of
    /// ResizableWindow's bottom-right resize corner (26pt).
    #[test]
    fn footer_controls_clear_resize_corner() {
        let _g = ui_lock();
        for (w, h) in [(1280.0, 800.0), (1040.0, 680.0)] {
            let mut u = UiHarness::new();
            u.set_zoom(100);
            test_probe::GEOMETRY.lock().reset();
            u.frame(w, h, vec![], egui::Modifiers::NONE);
            let g = u.geom();
            // Resize corner rect: bottom-right 26pt of the editor rect,
            // inside the footer strip's coordinate space.
            let corner = Rect::from_min_size(
                Pos2::new(w - 26.0, h - 26.0),
                Vec2::splat(26.0),
            );
            let about = g.about_btn_rect;
            assert!(about.width() > 0.0, "About button laid out");
            assert!(
                !about.intersects(corner),
                "About button {:?} overlaps resize corner {:?} at {w}x{h}",
                about,
                corner
            );
            assert!(
                about.right() <= w - 26.0,
                "About button right {} must end before the 26pt corner ({} at {w}x{h})",
                about.right(),
                w - 26.0
            );
            let zoom = g.zoom_rect;
            assert!(!zoom.intersects(corner), "zoom button overlaps corner");
        }
    }

    /// Visual issue (Sine Gen row): the label, toggle pill and ACTIVE chip
    /// share one vertical midline (within 1pt).
    #[test]
    fn param_panel_header_row_is_vertically_centered() {
        let _g = ui_lock();
        let mut u = UiHarness::new();
        u.set_zoom(100);
        test_probe::GEOMETRY.lock().reset();
        u.frame(1280.0, 800.0, vec![], egui::Modifiers::NONE);
        let g = u.geom();
        assert!(g.header_row_rect.height() > 0.0, "header row laid out");
        let base = g.header_toggle_cy;
        assert!(
            (g.header_label_cy - base).abs() <= 1.0,
            "label cy {} must match toggle cy {base} (diff {})",
            g.header_label_cy,
            g.header_label_cy - base
        );
        assert!(
            (g.header_state_cy - base).abs() <= 1.0,
            "state chip cy {} must match toggle cy {base}",
            g.header_state_cy
        );
    }

    fn text_width_for_test(u: &UiHarness, text: &str, font: egui::FontId) -> f32 {
        u.ctx.fonts(|f| {
            f.layout_no_wrap(text.to_owned(), font, Color32::WHITE)
                .size()
                .x
        })
    }
}
