//! Aki design tokens for the AkiFX egui GUI (active pack: Mint Fresh).
//!
//! Every color in the UI comes from a [`ColorPack`] — one theme is one struct
//! ([`MINT_FRESH`]), and component code never hardcodes a color. Fonts follow
//! the four-family Aki system: Plus Jakarta Sans (UI), Fraunces 72pt
//! (display/brand), IBM Plex Mono (readouts), and Noto Sans SC as the CJK
//! fallback. All embedded fonts are OFL-licensed (`assets/fonts/OFL-*.txt`).

#[cfg(not(test))]
use nih_plug_egui::egui::FontData;
use nih_plug_egui::egui::{self, Color32, CornerRadius, FontDefinitions, FontFamily, Rect, RichText, Stroke, StrokeKind, Vec2};
use std::sync::atomic::Ordering;

// ---------------------------------------------------------------------------
// Layout scales — only these radii and gaps may be used (no 4px/6px corners)
// ---------------------------------------------------------------------------

/// Corner radius scale (px): small elements / medium panels / cards / hero panels.
pub mod radius {
    pub const SM: f32 = 10.0;
    pub const MD: f32 = 16.0;
    pub const LG: f32 = 24.0;
}

/// Spacing scale (px).
pub mod space {
    pub const S2: f32 = 8.0;
    pub const S3: f32 = 12.0;
    pub const S4: f32 = 16.0;
    pub const S6: f32 = 24.0;
}

// ---------------------------------------------------------------------------
// ColorPack — one theme is one struct; components only read semantic tokens
// ---------------------------------------------------------------------------

/// A complete color pack (theme). Mirrors the Aki design-system token list:
/// base surfaces, three text levels, accents, the three-color gradient ramp,
/// aurora glow intensities, and the glass material tokens.
pub struct ColorPack {
    // Read by the theme tests (name and WCAG token checks), no runtime reader.
    #[cfg_attr(not(test), allow(dead_code))]
    pub name: &'static str,
    /// True for dark packs (light packs would need darkened ramp for text).
    pub dark: bool,

    // Base surfaces
    pub bg_base: Color32,
    pub surface_1: Color32,
    pub surface_2: Color32,
    /// Contrast-panel surface (dark anchor panel; hosts the spectrum view).
    pub surface_contrast: Color32,
    pub border: Color32,

    // Text (three levels) + contrast-panel text
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_tertiary: Color32,
    pub text_on_contrast: Color32,

    // Accents
    pub accent: Color32,
    pub accent_hover: Color32,
    pub accent_secondary: Color32,
    /// Warm accent (special highlights: threshold curve, warm badges).
    pub accent_tertiary: Color32,

    // Status
    // Read by the theme tests (WCAG token checks), no runtime reader.
    #[cfg_attr(not(test), allow(dead_code))]
    pub success: Color32,
    pub error: Color32,
    pub warning: Color32,

    // Gradient ramp: deep (structure) → mid (atmosphere) → light (highlights)
    pub grad_a: Color32,
    pub grad_b: Color32,
    pub grad_c: Color32,

    /// Aurora glow intensities (0..=1) for the four background blobs.
    pub aurora: [f32; 4],

    // Liquid glass material (translucent fills over the aurora curtain)
    pub liquid_bg: Color32,
    pub liquid_border: Color32,
    /// 1px top specular highlight.
    pub specular: Color32,
    /// 1px bottom inner shade (glass thickness).
    pub inner_shade: Color32,
    /// Inset double-bezel inner line.
    pub bezel_inner_line: Color32,
    /// Frosted strip fill (title bar / footer).
    pub glass_bg: Color32,
    /// Shadow tint (pure RGB; alpha applied where used). Shadows never mix
    /// pure black — always the theme's dark tint.
    pub shadow_tint: Color32,
}

/// Light · Mint Fresh — the family pack. Low-saturation, high-luminance
/// cream-green base with breathing grass tones; deep ink-green carries text
/// and the dark contrast anchor. Values transcribed verbatim from the
/// design system (§3.4 + appendix B mint tokens).
pub static MINT_FRESH: ColorPack = ColorPack {
    name: "Mint Fresh",
    dark: false,

    bg_base: Color32::from_rgb(0xE8, 0xF0, 0xE5),
    surface_1: Color32::from_rgb(0xF4, 0xF8, 0xF0),
    surface_2: Color32::from_rgb(0xDC, 0xE7, 0xDA),
    surface_contrast: Color32::from_rgb(0x22, 0x36, 0x2A),
    border: Color32::from_rgb(0x6E, 0x84, 0x74),

    // Text levels tuned to WCAG AA (≥ 4.5:1) on the glass card, strip and
    // surface_2 backgrounds; see the contrast tests at the bottom of the file.
    text_primary: Color32::from_rgb(0x2F, 0x4A, 0x3A),
    text_secondary: Color32::from_rgb(0x4F, 0x5B, 0x51),
    text_tertiary: Color32::from_rgb(0x57, 0x64, 0x5A),
    text_on_contrast: Color32::from_rgb(0xE8, 0xF0, 0xE5),

    accent: Color32::from_rgb(0x3D, 0x62, 0x4C),
    accent_hover: Color32::from_rgb(0x32, 0x51, 0x3F),
    accent_secondary: Color32::from_rgb(0x40, 0x6A, 0x55),
    accent_tertiary: Color32::from_rgb(0xD9, 0xA3, 0x8E),

    success: Color32::from_rgb(0x35, 0x70, 0x4D),
    error: Color32::from_rgb(0xD5, 0x57, 0x4D),
    warning: Color32::from_rgb(0x7E, 0x53, 0x10),

    grad_a: Color32::from_rgb(0x8F, 0xA8, 0x9A),
    grad_b: Color32::from_rgb(0xA3, 0xC4, 0xA9),
    grad_c: Color32::from_rgb(0xB5, 0xD7, 0xC3),

    aurora: [0.15, 0.10, 0.06, 0.04],

    // Material tokens as premultiplied constants (`from_rgba_unmultiplied`
    // is not const). Premultiply math: rgb × a/255.
    // liquid_bg        = rgba(255, 255, 255, 0.55) → (140, 140, 140, 140)
    // liquid_border    = rgba(255, 255, 255, 0.65) → (166, 166, 166, 166)
    // specular         = rgba(255, 255, 255, 0.85) → (217, 217, 217, 217)
    // inner_shade      = rgba(47, 58, 50, 0.08)    → (4, 5, 4, 20)
    // glass_bg         = rgba(244, 248, 240, 0.68) → (166, 168, 163, 173)
    liquid_bg: Color32::from_rgba_premultiplied(140, 140, 140, 140),
    liquid_border: Color32::from_rgba_premultiplied(166, 166, 166, 166),
    specular: Color32::from_rgba_premultiplied(217, 217, 217, 217),
    inner_shade: Color32::from_rgba_premultiplied(4, 5, 4, 20),
    bezel_inner_line: Color32::from_rgba_premultiplied(0, 0, 0, 10),
    glass_bg: Color32::from_rgba_premultiplied(166, 168, 163, 173),
    shadow_tint: Color32::from_rgb(0x2F, 0x3A, 0x32),
};

/// The active color pack. Adding a theme later = adding another `ColorPack`
/// here plus a picker; no component code changes.
pub fn pal() -> &'static ColorPack {
    &MINT_FRESH
}

/// Flow-border / glow color for the current theme. On light themes the ramp
/// must be darkened for arcs and thin lines (§6.4.3: 75% ramp + 25% black).
pub fn flow_color(c: Color32) -> Color32 {
    if pal().dark {
        c
    } else {
        mix(c, Color32::BLACK, 0.25)
    }
}

/// Grain color for the noise overlay: white grain on dark themes, black
/// grain on light themes (same 0–9/255 alpha band).
pub fn grain_color() -> Color32 {
    if pal().dark {
        Color32::WHITE
    } else {
        Color32::BLACK
    }
}

// ---------------------------------------------------------------------------
// System display scale (AUTO zoom)
// ---------------------------------------------------------------------------

/// The system display scale factor (1.0 = 96 DPI). baseview does not apply
/// DPI scaling to the egui renderer on Windows, so AUTO zoom reads this
/// directly and multiplies every font size by it. Cached after first read.
pub fn system_scale_factor() -> f32 {
    static SCALE: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
    *SCALE.get_or_init(|| system_scale_factor_uncached().clamp(1.0, 3.0))
}

#[cfg(windows)]
fn system_scale_factor_uncached() -> f32 {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetDC(hwnd: *mut core::ffi::c_void) -> *mut core::ffi::c_void;
        fn ReleaseDC(hwnd: *mut core::ffi::c_void, hdc: *mut core::ffi::c_void) -> i32;
    }
    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn GetDeviceCaps(hdc: *mut core::ffi::c_void, index: i32) -> i32;
    }
    const LOGPIXELSX: i32 = 88;
    unsafe {
        let hdc = GetDC(std::ptr::null_mut());
        let dpi = if hdc.is_null() {
            96
        } else {
            let dpi = GetDeviceCaps(hdc, LOGPIXELSX);
            ReleaseDC(std::ptr::null_mut(), hdc);
            if dpi > 0 { dpi } else { 96 }
        };
        dpi as f32 / 96.0
    }
}

#[cfg(not(windows))]
fn system_scale_factor_uncached() -> f32 {
    1.0
}

// ---------------------------------------------------------------------------
// Derived-color helpers — the `color-mix(...)` equivalents (§3.6)
// ---------------------------------------------------------------------------

/// Linear blend of two opaque colors (`t` = 0 → `a`, 1 → `b`).
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

/// `color-mix(in srgb, c X%, transparent)` — same color, scaled alpha.
pub fn with_alpha(c: Color32, alpha01: f32) -> Color32 {
    let a = (alpha01.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

/// Shadow used by glass cards (shadow-2: tight layer + large soft layer is
/// approximated with egui's single shadow — offset down, wide blur).
pub fn card_shadow() -> egui::epaint::Shadow {
    egui::epaint::Shadow {
        offset: [0, 6],
        blur: 18,
        spread: 0,
        color: with_alpha(pal().shadow_tint, 0.35),
    }
}

// ---------------------------------------------------------------------------
// Font IDs + zoom
// ---------------------------------------------------------------------------

/// UI font zoom, percent (50–200). Driven by the footer zoom control and
/// persisted through `AkiFxParams::ui_zoom`.
static FONT_ZOOM_PCT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(100);

/// Set the font zoom percent (clamped 50–200).
pub fn set_font_zoom_pct(pct: u32) {
    FONT_ZOOM_PCT.store(pct.clamp(50, 200), Ordering::Relaxed);
}

/// Current font zoom as a multiplier (1.0 = 100%).
pub fn font_zoom() -> f32 {
    FONT_ZOOM_PCT.load(Ordering::Relaxed) as f32 / 100.0
}

/// Current font zoom in raw percent (for change detection).
pub fn font_zoom_pct() -> u32 {
    FONT_ZOOM_PCT.load(Ordering::Relaxed)
}

/// Serializes headless tests that read or write the process-global UI zoom.
/// Test modules in `gui` and `gui::widgets` share this one lock: without it a
/// parallel test that leaves the zoom at 200% changes the pixel sizes the
/// slider harness lays out with.
#[cfg(test)]
pub fn ui_test_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// Zoom-scaled size helper.
fn zs(size: f32) -> f32 {
    size * font_zoom()
}

/// Scale a design-point dimension by the current UI zoom (fonts and layout
/// geometry share this single factor so panels never clip their text).
pub fn scaled(size: f32) -> f32 {
    zs(size)
}

/// Size (in points) of the bottom-right resize corner painted by
/// `ResizableWindow`. `render_footer` reserves this much space before the
/// right-hand About / zoom cluster so the corner never overlaps a control.
pub const RESIZE_CORNER_SIZE: f32 = 26.0;

/// Unfilled track / rail color for sliders and the peak-meter trough:
/// dark enough that the accent fill reads as clearly distinct from it
/// (>= 3:1) and the neutral tick / primary text stay readable on it.
pub fn rail_trough() -> Color32 {
    let p = pal();
    mix(p.surface_2, p.border, 0.45)
}

/// Meter fill above 0 dB (hot): a deepened error red that stays visible on
/// the light trough (>= 3:1) while reading as clipping.
pub fn meter_hot() -> Color32 {
    let p = pal();
    mix(p.error, p.surface_contrast, 0.40)
}

/// Outlined reference mark (0 dB / neutral anchor): dark outer stroke with
/// a light inner core, so the mark stays visible against the light trough
/// (outer vs trough) and against the dark accent/hot fill (inner vs fill)
/// when the bar passes through it.
pub fn reference_tick(painter: &egui::Painter, x: f32, y0: f32, y1: f32, width: f32) {
    let p = pal();
    painter.line_segment(
        [egui::pos2(x, y0), egui::pos2(x, y1)],
        Stroke::new(width, p.text_primary),
    );
    let inner = (width * 0.42).max(1.25);
    painter.line_segment(
        [
            egui::pos2(x, y0 + inner * 0.5),
            egui::pos2(x, y1 - inner * 0.5),
        ],
        Stroke::new(inner, p.surface_1),
    );
}

/// High-contrast keyboard focus ring (2px accent outline outside `rect`).
/// Accent (#3D624C) has ≥ 4.5:1 contrast on every light surface token.
pub fn focus_ring(painter: &egui::Painter, rect: Rect, corner: CornerRadius) {
    let p = pal();
    painter.rect_stroke(
        rect.expand(1.5),
        corner,
        Stroke::new(2.0, p.accent),
        StrokeKind::Outside,
    );
}

/// UI body — Plus Jakarta Sans Regular.
pub fn body(size: f32) -> egui::FontId {
    egui::FontId::new(zs(size), FontFamily::Name("sans".into()))
}

/// Emphasized UI text — Plus Jakarta Sans Medium (labels, buttons).
pub fn sans_medium(size: f32) -> egui::FontId {
    egui::FontId::new(zs(size), FontFamily::Name("sans_medium".into()))
}

/// Strong UI text — Plus Jakarta Sans SemiBold (eyebrows, selected chips).
pub fn sans_semibold(size: f32) -> egui::FontId {
    egui::FontId::new(zs(size), FontFamily::Name("sans_semibold".into()))
}

/// Display titles — Fraunces 72pt SemiBold (brand wordmark, card titles).
pub fn heading(size: f32) -> egui::FontId {
    egui::FontId::new(zs(size), FontFamily::Name("display".into()))
}

/// Display italic — Fraunces Italic (signature quote line only).
pub fn display_italic(size: f32) -> egui::FontId {
    egui::FontId::new(zs(size), FontFamily::Name("display_italic".into()))
}

/// Monospace readouts — IBM Plex Mono Regular.
pub fn mono(size: f32) -> egui::FontId {
    egui::FontId::new(zs(size), FontFamily::Name("mono".into()))
}

/// Monospace Medium (secondary readouts, badges).
pub fn mono_medium(size: f32) -> egui::FontId {
    egui::FontId::new(zs(size), FontFamily::Name("mono_medium".into()))
}

/// Monospace SemiBold (primary value readouts).
pub fn mono_semibold(size: f32) -> egui::FontId {
    egui::FontId::new(zs(size), FontFamily::Name("mono_semibold".into()))
}

// ---------------------------------------------------------------------------
// Visual theme
// ---------------------------------------------------------------------------

/// Rewrite the egui dark theme using Aurora Dusk tokens.
pub fn configure_visuals(ctx: &egui::Context) {
    let p = pal();
    let mut v = if p.dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };

    // Base fills stay transparent — the painted aurora curtain shows through.
    v.panel_fill = Color32::TRANSPARENT;
    v.window_fill = p.liquid_bg;
    v.extreme_bg_color = p.surface_contrast;

    // Selection = gradient highlight color (signature ::selection, §13.6)
    v.selection.bg_fill = with_alpha(p.grad_b, 0.32);
    v.selection.stroke = Stroke::new(1.0, p.accent);

    // Widget fills
    v.widgets.noninteractive.bg_fill = p.surface_2;
    v.widgets.inactive.bg_fill = p.surface_2;
    v.widgets.hovered.bg_fill = mix(p.surface_2, p.accent, 0.08);
    v.widgets.active.bg_fill = with_alpha(p.accent, 0.12);
    v.widgets.noninteractive.weak_bg_fill = p.surface_2;
    v.widgets.inactive.weak_bg_fill = p.surface_2;
    v.widgets.hovered.weak_bg_fill = mix(p.surface_2, p.accent, 0.08);
    v.widgets.active.weak_bg_fill = with_alpha(p.accent, 0.12);

    // Widget strokes — borders from the pack, hover from the ramp
    v.widgets.noninteractive.bg_stroke = Stroke::new(0.5, p.border);
    v.widgets.inactive.bg_stroke = Stroke::new(0.5, p.border);
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, with_alpha(p.accent, 0.6));
    v.widgets.active.bg_stroke = Stroke::new(1.0, p.accent);

    // Text
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.text_primary);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, p.text_secondary);
    v.widgets.hovered.fg_stroke = Stroke::new(1.0, p.text_primary);
    v.widgets.active.fg_stroke = Stroke::new(1.0, p.text_primary);

    // Corner radii — only the scale values (buttons/widgets SM, windows MD)
    v.window_corner_radius = CornerRadius::same(radius::MD as u8);
    v.menu_corner_radius = CornerRadius::same(radius::SM as u8);
    v.widgets.noninteractive.corner_radius = CornerRadius::same(radius::SM as u8);
    v.widgets.inactive.corner_radius = CornerRadius::same(radius::SM as u8);
    v.widgets.hovered.corner_radius = CornerRadius::same(radius::SM as u8);
    v.widgets.active.corner_radius = CornerRadius::same(radius::SM as u8);
    v.widgets.open.corner_radius = CornerRadius::same(radius::SM as u8);

    // Windows: glass card treatment (translucent + border + soft shadow)
    v.window_shadow = card_shadow();
    v.window_stroke = Stroke::new(1.0, p.liquid_border);

    // Window corner / resize grip — also read by the footer to keep its
    // controls clear of the resize corner.
    v.resize_corner_size = RESIZE_CORNER_SIZE;

    ctx.set_visuals(v);
    apply_text_styles(ctx);
}

/// Text styles per the design-system size ladder. Re-applied when the zoom
/// level changes (baseview ignores `pixels_per_point`, so zoom = font sizes).
/// Spacing follows the same zoom factor so scaled copy never collides.
pub fn apply_text_styles(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(8.0, 3.0) * font_zoom();
    style.spacing.scroll = scroll_style();
    style.text_styles.insert(egui::TextStyle::Body, body(14.0));
    style.text_styles.insert(egui::TextStyle::Button, sans_medium(14.0));
    style.text_styles.insert(egui::TextStyle::Heading, heading(22.0));
    style.text_styles.insert(egui::TextStyle::Small, body(13.0));
    style.text_styles.insert(egui::TextStyle::Monospace, mono(13.0));
    ctx.set_style(style);
}

/// Thin floating scroll bar that is visible whenever the content overflows —
/// even when the pointer is elsewhere — so an overflowing list always shows a
/// clear "more below" cue instead of silently clipping.
pub fn scroll_style() -> egui::style::ScrollStyle {
    egui::style::ScrollStyle {
        floating: true,
        bar_width: 10.0,
        handle_min_length: 16.0,
        bar_inner_margin: 4.0,
        bar_outer_margin: 0.0,
        floating_width: 6.0,
        // Reserve room for the bar so it never sits on top of row content.
        floating_allocated_width: 6.0,
        foreground_color: true,
        dormant_background_opacity: 0.0,
        active_background_opacity: 0.0,
        interact_background_opacity: 0.6,
        dormant_handle_opacity: 1.0,
        active_handle_opacity: 1.0,
        interact_handle_opacity: 1.0,
    }
}

// ---------------------------------------------------------------------------
// Font loading
// ---------------------------------------------------------------------------

/// Whether the bytes look like a font epaint can parse (TrueType/OTF). egui
/// panics on unparsable font data inside the host's process — which takes the
/// whole DAW down — so every asset is validated here and silently skipped if
/// it is not a font.
#[cfg(not(test))]
fn is_font_file(bytes: &[u8]) -> bool {
    // sfnt magic numbers: 0x00010000 (TrueType), 'OTTO' (CFF OpenType),
    // 'true'/'ttcf' (legacy TrueType / collection).
    bytes.starts_with(&[0x00, 0x01, 0x00, 0x00])
        || bytes.starts_with(b"OTTO")
        || bytes.starts_with(b"true")
        || bytes.starts_with(b"ttcf")
}

/// Register one validated static font into the definitions.
#[cfg(not(test))]
fn register(fonts: &mut FontDefinitions, id: &str, bytes: &'static [u8]) {
    if is_font_file(bytes) {
        fonts
            .font_data
            .insert(id.to_owned(), FontData::from_static(bytes).into());
    }
}

/// Load the Aki three-family font system:
/// - Plus Jakarta Sans Regular/Medium/SemiBold → UI text
/// - Fraunces 72pt SemiBold + Italic → display titles, signature quote
/// - IBM Plex Mono Regular/Medium/SemiBold → numeric readouts
/// - Noto Sans SC → CJK fallback (appended, so it only serves CJK glyphs)
///
/// Files that fail validation are skipped (egui falls back to built-ins).
#[cfg_attr(test, allow(unused_mut))]
pub fn load_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    #[cfg(not(test))]
    {
        register(
            &mut fonts,
            "sans",
            include_bytes!("../../assets/fonts/PlusJakartaSans-Regular.ttf"),
        );
        register(
            &mut fonts,
            "sans_medium",
            include_bytes!("../../assets/fonts/PlusJakartaSans-Medium.ttf"),
        );
        register(
            &mut fonts,
            "sans_semibold",
            include_bytes!("../../assets/fonts/PlusJakartaSans-SemiBold.ttf"),
        );
        register(
            &mut fonts,
            "display",
            include_bytes!("../../assets/fonts/Fraunces72pt-SemiBold.ttf"),
        );
        register(
            &mut fonts,
            "display_italic",
            include_bytes!("../../assets/fonts/Fraunces72pt-Italic.ttf"),
        );
        register(
            &mut fonts,
            "mono",
            include_bytes!("../../assets/fonts/IBMPlexMono-Regular.ttf"),
        );
        register(
            &mut fonts,
            "mono_medium",
            include_bytes!("../../assets/fonts/IBMPlexMono-Medium.ttf"),
        );
        register(
            &mut fonts,
            "mono_semibold",
            include_bytes!("../../assets/fonts/IBMPlexMono-SemiBold.ttf"),
        );
        register(
            &mut fonts,
            "noto_sans_sc",
            include_bytes!("../../assets/fonts/NotoSansSC-Regular.otf"),
        );

        // Default proportional UI text = Plus Jakarta Sans
        if let Some(family) = fonts.families.get_mut(&FontFamily::Proportional) {
            family.insert(0, "sans_semibold".to_owned());
            family.insert(0, "sans_medium".to_owned());
            family.insert(0, "sans".to_owned());
            // CJK fallback: appended after Latin so it only activates for CJK glyphs
            family.push("noto_sans_sc".to_owned());
        }
        // Default Monospace family = IBM Plex Mono
        fonts
            .families
            .insert(FontFamily::Monospace, vec!["mono".to_owned(), "noto_sans_sc".to_owned()]);

        // CRITICAL: custom families referenced by FontId::new(.., Name(..))
        // MUST be bound here or any text laid out with them panics
        // ('FontFamily::Name(...) is not bound to any fonts').
        let cjk = "noto_sans_sc".to_owned();
        let bind = |fonts: &mut FontDefinitions, name: &str, primary: &str, fallbacks: Vec<String>| {
            let mut chain = vec![primary.to_owned()];
            chain.extend(fallbacks);
            chain.push(cjk.clone());
            fonts
                .families
                .insert(FontFamily::Name(name.into()), chain);
        };
        bind(&mut fonts, "sans", "sans", vec![]);
        bind(&mut fonts, "sans_medium", "sans_medium", vec![]);
        bind(&mut fonts, "sans_semibold", "sans_semibold", vec![]);
        bind(&mut fonts, "display", "display", vec!["sans".to_owned()]);
        bind(&mut fonts, "display_italic", "display_italic", vec!["sans".to_owned()]);
        bind(&mut fonts, "mono", "mono", vec![]);
        bind(&mut fonts, "mono_medium", "mono_medium", vec![]);
        bind(&mut fonts, "mono_semibold", "mono_semibold", vec![]);
    }

    ctx.set_fonts(fonts);
    apply_text_styles(ctx);
}

/// Test-only font setup: binds the named families used by the theme to the
/// built-in default fonts (no multi-MB asset embedded in the test binary) so
/// headless render tests can lay out the real editor UI.
#[cfg(test)]
pub fn load_test_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    for name in [
        "sans",
        "sans_medium",
        "sans_semibold",
        "display",
        "display_italic",
        "mono",
        "mono_medium",
        "mono_semibold",
    ] {
        // Reuse epaint's bundled default proportional face for every named
        // family; widths differ from the real fonts but the families resolve.
        let mut chain = fonts
            .families
            .get(&FontFamily::Proportional)
            .cloned()
            .unwrap_or_default();
        if name.starts_with("mono") {
            chain = fonts
                .families
                .get(&FontFamily::Monospace)
                .cloned()
                .unwrap_or_default();
        }
        fonts.families.insert(FontFamily::Name(name.into()), chain);
    }
    ctx.set_fonts(fonts);
    configure_visuals(ctx);
}

// ---------------------------------------------------------------------------
// UI helpers
// ---------------------------------------------------------------------------

/// Eyebrow label (§2): 10px SemiBold, uppercase, tertiary color. egui has no
/// letter-spacing API, so the 0.14em tracking is approximated by spacing the
/// capitals with hair spaces.
pub fn eyebrow(text: &str) -> RichText {
    RichText::new(eyebrow_text(text))
        .font(sans_semibold(11.0))
        .color(pal().text_tertiary)
}

/// The exact uppercase + hair-space tracked string [`eyebrow`] renders
/// (exposed so layout code can measure its width).
pub fn eyebrow_text(text: &str) -> String {
    spaced_caps(text)
}

fn spaced_caps(text: &str) -> String {
    let upper = text.to_uppercase();
    let mut out = String::with_capacity(upper.len() * 2);
    for (i, ch) in upper.chars().enumerate() {
        if i > 0 {
            out.push('\u{200A}'); // hair space — stands in for letter-spacing
        }
        out.push(ch);
    }
    out
}

/// Power toggle pill: 52×28 track with a 20px knob, accent 12% fill when on.
/// Returns the `Response` — call `.clicked()` on it to toggle.
pub fn power_toggle(ui: &mut egui::Ui, on: bool) -> egui::Response {
    let p = pal();
    let s = font_zoom();
    let desired_size = Vec2::new(52.0 * s, 28.0 * s);
    let (rect, response) = ui.allocate_exact_size(desired_size, egui::Sense::click());

    if response.has_focus() {
        focus_ring(ui.painter(), rect, CornerRadius::same(radius::SM as u8));
    }

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();

        // Track — accent 12% + accent border when on, surface_2 otherwise
        let track_fill = if on { with_alpha(p.accent, 0.12) } else { p.surface_2 };
        let track_stroke = if on { p.accent } else { p.border };
        painter.rect_filled(rect, radius::SM, track_fill);
        painter.rect_stroke(rect, radius::SM, Stroke::new(1.0, track_stroke), StrokeKind::Inside);

        // Soft accent glow when on (active element only, layered stroke)
        if on {
            painter.rect_stroke(
                rect,
                radius::SM,
                Stroke::new(2.0, with_alpha(p.accent, 0.25)),
                StrokeKind::Outside,
            );
        }

        // Knob
        let knob_r = 10.0 * s;
        let knob_y = rect.center().y;
        let knob_x = if on {
            rect.right() - knob_r - 3.0 * s
        } else {
            rect.left() + knob_r + 3.0 * s
        };
        let knob_center = egui::pos2(knob_x, knob_y);
        let knob_fill = if on { p.accent } else { p.text_tertiary };
        painter.circle_filled(knob_center, knob_r, knob_fill);
        if response.has_focus() {
            painter.circle_stroke(knob_center, knob_r + 2.0, Stroke::new(1.0, p.accent));
        }
    }

    response
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG 2.x relative luminance of an opaque sRGB color.
    fn luminance(c: Color32) -> f32 {
        let lin = |v: u8| {
            let s = v as f32 / 255.0;
            if s <= 0.04045 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
    }

    fn contrast(a: Color32, b: Color32) -> f32 {
        let (la, lb) = (luminance(a), luminance(b));
        let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
        (hi + 0.05) / (lo + 0.05)
    }

    fn over(bg: Color32, fg: Color32, alpha: f32) -> Color32 {
        let t = alpha.clamp(0.0, 1.0);
        let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
        Color32::from_rgb(m(bg.r(), fg.r()), m(bg.g(), fg.g()), m(bg.b(), fg.b()))
    }

    /// Every surface a body/UI text token is painted on.
    fn text_surfaces() -> Vec<(&'static str, Color32)> {
        let p = pal();
        let glass = over(p.bg_base, Color32::WHITE, 0.55);
        let strip = over(p.bg_base, Color32::from_rgb(244, 248, 240), 0.68);
        let state_fill = over(glass, p.accent, 0.10);
        let pill_fill = over(glass, p.accent, 0.13);
        vec![
            ("bg_base", p.bg_base),
            ("surface_1", p.surface_1),
            ("surface_2", p.surface_2),
            ("glass card", glass),
            ("frosted strip", strip),
            ("active row", state_fill),
            ("selected pill", pill_fill),
        ]
    }

    #[test]
    fn text_tokens_meet_wcag_aa_on_all_surfaces() {
        let p = pal();
        for (name, fg) in [
            ("text_primary", p.text_primary),
            ("text_secondary", p.text_secondary),
            ("text_tertiary", p.text_tertiary),
            ("accent", p.accent),
            ("accent_hover", p.accent_hover),
            ("accent_secondary", p.accent_secondary),
            ("warning", p.warning),
            ("success", p.success),
        ] {
            for (surface_name, bg) in text_surfaces() {
                let ratio = contrast(fg, bg);
                assert!(
                    ratio >= 4.5,
                    "{name} on {surface_name}: contrast {ratio:.2}:1 < 4.5:1"
                );
            }
        }
        // Warning text on its own 12% engaged-bypass fill.
        let warn_fill = over(over(p.bg_base, Color32::from_rgb(244, 248, 240), 0.68), p.warning, 0.12);
        assert!(
            contrast(p.warning, warn_fill) >= 4.5,
            "warning on its engaged fill: {:.2}:1",
            contrast(p.warning, warn_fill)
        );
        // Text and indicator tokens on the dark contrast panel (spectrum
        // view, meter fill / hot region / clip bar).
        assert!(contrast(p.text_on_contrast, p.surface_contrast) >= 4.5);
        assert!(contrast(p.grad_b, p.surface_contrast) >= 3.0);
        assert!(contrast(p.accent_tertiary, p.surface_contrast) >= 3.0);
        assert!(
            contrast(p.error, p.surface_contrast) >= 3.0,
            "error indicator on contrast panel: {:.2}:1",
            contrast(p.error, p.surface_contrast)
        );
    }

    #[test]
    fn border_and_focus_ring_meet_wcag_non_text_3to1() {
        let p = pal();
        for (surface_name, bg) in text_surfaces() {
            let ratio = contrast(p.border, bg);
            assert!(
                ratio >= 3.0,
                "border on {surface_name}: contrast {ratio:.2}:1 < 3.0:1"
            );
        }
        // Focus ring uses accent against the surfaces it is painted on.
        for (surface_name, bg) in text_surfaces() {
            let ratio = contrast(p.accent, bg);
            assert!(
                ratio >= 3.0,
                "focus ring (accent) on {surface_name}: contrast {ratio:.2}:1 < 3.0:1"
            );
        }
    }

    /// Custom rail colours must remain readable:
    /// - the trough is distinct from the accent fill (>= 3:1),
    /// - primary text and the reference tick outer stroke stay >= 4.5:1 on it,
    /// - the meter hot fill is distinct from the trough (>= 3:1) and the
    ///   light tick core stays >= 3:1 on accent / hot.
    #[test]
    fn rail_trough_and_meter_hot_contrast() {
        let p = pal();
        let trough = rail_trough();
        let hot = meter_hot();
        let glass = over(p.bg_base, Color32::WHITE, 0.55);
        let strip = over(p.bg_base, Color32::from_rgb(244, 248, 240), 0.68);
        assert!(
            contrast(p.accent, trough) >= 3.0,
            "accent fill vs trough: {:.2}:1",
            contrast(p.accent, trough)
        );
        assert!(
            contrast(p.text_primary, trough) >= 4.5,
            "text_primary on trough: {:.2}:1",
            contrast(p.text_primary, trough)
        );
        assert!(
            contrast(p.surface_1, p.accent) >= 3.0,
            "light tick core on accent: {:.2}:1",
            contrast(p.surface_1, p.accent)
        );
        assert!(
            contrast(hot, trough) >= 3.0,
            "meter hot fill vs trough: {:.2}:1",
            contrast(hot, trough)
        );
        assert!(
            contrast(p.surface_1, hot) >= 3.0,
            "light tick core on hot fill: {:.2}:1",
            contrast(p.surface_1, hot)
        );
        assert!(
            contrast(p.accent, strip) >= 3.0,
            "accent fill on strip: {:.2}:1",
            contrast(p.accent, strip)
        );
        assert!(
            contrast(p.accent, glass) >= 3.0,
            "accent fill on card: {:.2}:1",
            contrast(p.accent, glass)
        );
    }

    #[test]
    fn text_color_ladder_stays_ordered() {
        let p = pal();
        assert!(luminance(p.text_primary) < luminance(p.text_secondary));
        assert!(luminance(p.text_secondary) <= luminance(p.text_tertiary));
    }

    #[test]
    fn aurora_dusk_tokens_are_distinct() {
        let p = pal();
        assert_eq!(p.name, "Mint Fresh");
        assert!(!p.dark);
        assert_ne!(p.bg_base, p.surface_1);
        assert_ne!(p.surface_1, p.surface_2);
        assert_ne!(p.text_primary, p.text_secondary);
        assert_ne!(p.text_secondary, p.text_tertiary);
        // Ramp is a real deep→light progression
        assert_ne!(p.grad_a, p.grad_b);
        assert_ne!(p.grad_b, p.grad_c);
        // Accents and status colors are all distinct
        assert_ne!(p.accent, p.accent_secondary);
        assert_ne!(p.accent_secondary, p.accent_tertiary);
        assert_ne!(p.error, p.success);
    }

    #[test]
    fn aurora_intensities_descend() {
        let p = pal();
        assert!(p.aurora[0] > p.aurora[1]);
        assert!(p.aurora[1] > p.aurora[2]);
        assert!(p.aurora[2] > p.aurora[3]);
    }

    #[test]
    fn mix_and_alpha_helpers() {
        let a = Color32::from_rgb(0, 0, 0);
        let b = Color32::from_rgb(255, 255, 255);
        let mid = mix(a, b, 0.5);
        assert_eq!(mid, Color32::from_rgb(128, 128, 128));
        // with_alpha scales only alpha; egui premultiplies the channels in
        // linear space internally, so assert alpha exactly + channels never
        // brighter than the source.
        let faded = with_alpha(b, 0.1);
        let expected_a = (0.1f32 * 255.0).round() as u8;
        assert_eq!(faded.a(), expected_a);
        assert!(faded.r() <= b.r() && faded.g() <= b.g() && faded.b() <= b.b());
        // Full alpha is a no-op
        assert_eq!(with_alpha(b, 1.0), b);
    }

    #[test]
    fn eyebrow_uppercase() {
        let rt = eyebrow("modules");
        // Hair spaces stand in for letter-spacing; strip them back out.
        let cleaned: String = rt.text().chars().filter(|&c| c != '\u{200A}').collect();
        assert_eq!(cleaned, "MODULES");
        assert!(!rt.text().contains("modules"));
    }

    #[test]
    fn body_font_id_uses_pjs() {
        let _g = ui_test_lock();
        set_font_zoom_pct(100);
        let fid = body(14.0);
        assert_eq!(fid.family, FontFamily::Name("sans".into()));
        assert_eq!(fid.size, 14.0);
        let mono_fid = mono(13.0);
        assert_eq!(mono_fid.family, FontFamily::Name("mono".into()));
    }

    #[test]
    fn cjk_font_embedded() {
        use std::path::Path;
        let font_path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets/fonts/NotoSansSC-Regular.otf");
        assert!(
            font_path.exists(),
            "NotoSansSC-Regular.otf must exist at {}",
            font_path.display()
        );
        let meta = std::fs::metadata(&font_path).expect("failed to read font metadata");
        let size = meta.len();
        assert!(
            (1_000_000..=10_000_000).contains(&size),
            "NotoSansSC-Regular.otf size {} bytes not in 1MB..=10MB range",
            size
        );
    }

    #[test]
    fn aki_fonts_present_and_valid() {
        use std::path::Path;
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/fonts");
        let expected = [
            "PlusJakartaSans-Regular.ttf",
            "PlusJakartaSans-Medium.ttf",
            "PlusJakartaSans-SemiBold.ttf",
            "Fraunces72pt-SemiBold.ttf",
            "Fraunces72pt-Italic.ttf",
            "IBMPlexMono-Regular.ttf",
            "IBMPlexMono-Medium.ttf",
            "IBMPlexMono-SemiBold.ttf",
            "NotoSansSC-Regular.otf",
        ];
        for name in expected {
            let path = dir.join(name);
            let bytes = std::fs::read(&path).unwrap_or_else(|_| panic!("{} missing", name));
            assert!(
                bytes.len() > 50_000,
                "{} suspiciously small ({} bytes)",
                name,
                bytes.len()
            );
            assert!(
                bytes.starts_with(&[0x00, 0x01, 0x00, 0x00]) || bytes.starts_with(b"OTTO"),
                "{} is not a sfnt font",
                name
            );
        }
        // OFL licenses ship with the fonts: one SIL OFL 1.1 text per family
        for name in [
            "OFL-PlusJakartaSans.txt",
            "OFL-Fraunces.txt",
            "OFL-IBMPlexMono.txt",
            "OFL-NotoSansSC.txt",
        ] {
            let path = dir.join(name);
            let text = std::fs::read_to_string(&path)
                .unwrap_or_else(|_| panic!("{name} missing or unreadable"));
            assert!(
                text.contains("SIL Open Font License"),
                "{name} does not contain the SIL Open Font License text"
            );
        }
        // The font set is exactly the Aki families
        assert!(!dir.join("Inter-Regular.ttf").exists());
        assert!(!dir.join("CormorantGaramond-SemiBold.ttf").exists());
    }
}
