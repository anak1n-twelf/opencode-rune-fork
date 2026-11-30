//! Shell appearance requested by plugins. The state lives in a kernel slot so the shell can
//! read it without adding a field to App, and a plugin reset restores the shipped materials.

use std::hash::Hash;

use opencode_kernel::Slot;
use opencode_plugin_spec::AppearanceState;
use rune::Color;

use crate::App;
use crate::palette::Pal;

#[derive(Clone, Copy, Debug, Default)]
pub struct State {
    pub sidebar: f32,
    pub chat: f32,
    pub composer: f32,
    pub right: f32,
    pub panels: f32,
    pub blur: f32,
    pub glass: bool,
}

#[derive(Clone, Copy)]
pub enum Section { Sidebar, Chat, Composer, Right, Panels }

static SLOT: Slot<State> = Slot::new();

pub fn stamp(app: &App) -> u64 {
    let state = get(app);
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    [state.sidebar, state.chat, state.composer, state.right, state.panels, state.blur]
        .map(f32::to_bits)
        .hash(&mut hash);
    state.glass.hash(&mut hash);
    std::hash::Hasher::finish(&hash)
}

pub fn get(app: &App) -> State {
    app.kernel.slots.try_get(&SLOT).copied().unwrap_or_default()
}

pub fn apply(app: &mut App, value: AppearanceState) {
    let pct = |v: f64| (v.clamp(0.0, 100.0) / 100.0) as f32;
    let state = State {
        sidebar: pct(value.sidebar),
        chat: pct(value.chat),
        composer: pct(value.composer),
        right: pct(value.right),
        panels: pct(value.panels),
        blur: value.blur.clamp(0.0, 100.0) as f32,
        glass: value.glass,
    };
    *app.kernel.slots.get_or_default(&SLOT) = state;
}

pub fn reset(app: &mut App) {
    if let Some(state) = app.kernel.slots.try_get_mut(&SLOT) {
        *state = State::default();
    }
}

pub fn tint(app: &App, p: &Pal, color: Color, section: Section) -> Color {
    let state = get(app);
    let (amount, light_clear) = match section {
        Section::Sidebar => (state.sidebar, 0.75),
        Section::Chat => (state.chat, 0.60),
        Section::Composer => (state.composer, 0.60),
        Section::Right => (state.right, 0.65),
        Section::Panels => (state.panels, 0.60),
    };
    let amount = amount * if p.dark { 1.0 } else { light_clear };
    color.alpha(color.a * (1.0 - amount))
}

pub fn blur(app: &App) -> f32 { get(app).blur }

/// Whether a plugin has asked the shell for any see-through surface. While false the shell keeps
/// its shipped opaque fills, so turning every slider to zero restores the app exactly.
pub fn active(app: &App) -> bool {
    let state = get(app);
    state.sidebar > 0.0 || state.chat > 0.0 || state.composer > 0.0 || state.right > 0.0 || state.panels > 0.0
}

/// The window's own fill: the shipped page colour, or nothing at all while a plugin draws a
/// background behind the shell and each surface carries its own material (pond-desktop/src/styles.css,
/// `html.ocpp-active #root { background: transparent }`).
pub fn window_fill(app: &App, p: &Pal) -> rune::Color {
    if active(app) { rune::Color::TRANSPARENT } else { p.bg_deep }
}

/// A bar or panel that sits on the window frame (the titlebar row, the sidebar column). One tinted
/// layer, never two: the frame itself is transparent while a plugin is active.
pub fn frame_fill(app: &App, p: &Pal) -> rune::Color {
    tint(app, p, p.bg_deep, Section::Sidebar)
}

/// Adds Pond's inset rim and highlight when the active appearance requests glass.
pub fn edges(app: &App, surface: rune::El, p: &Pal, strong: bool) -> rune::El {
    if get(app).glass { opencode_ui::style::glass_edges(surface, p, strong) } else { surface }
}

/// Publishes the plugin-requested composer and overlay materials to the shared UI crates for the
/// frame being built. The base fills are resolved before installing the override, so moving a
/// slider never tints the previous frame's already-translucent colour a second time.
pub fn sync(app: &App, p: &Pal) {
    let state = get(app);
    let composer = tint(app, p, opencode_ui::style::base_composer_fill(p), Section::Composer);
    let composer_blur = if state.composer > 0.0 { state.blur } else { 0.0 };
    opencode_ui::style::set_composer_material(composer, composer_blur, state.composer > 0.0 && state.glass);

    // The header adds no layer of its own: the page already paints the conversation's colour, so a
    // second tint would darken the bar against the page. It frosts what passes under it instead,
    // with a floor of 16 pt so a slider left at zero still reads as glass rather than a hole
    // (Pond keeps 18 px for its menus whatever the slider says).
    let header = (state.chat > 0.0).then(|| (rune::Color::TRANSPARENT, state.blur.max(16.0)));
    opencode_ui::style::set_header_material(header);

    let overlay = tint(app, p, p.layer1, Section::Panels);
    // Pond's menus and dialogs stay readable over moving art: their CSS keeps at least 18 px of
    // frost whatever the large surfaces' blur says (pond-desktop/src/styles.css).
    let overlay_blur = if state.panels > 0.0 { state.blur.max(18.0) } else { 0.0 };
    opencode_ui::style::set_overlay_material(overlay, overlay_blur, state.panels > 0.0 && state.glass);
}

/// The palette inside the conversation/home page. Pond clears inner bg-base layers so sticky
/// headers, message blocks and code viewers follow the outer chat material instead of punching
/// opaque rectangles through it (pond-desktop/src/styles.css, content-surface token overrides).
pub fn page_palette(app: &App, p: &Pal) -> Pal {
    let state = get(app);
    if state.chat <= 0.0 {
        return *p;
    }
    let chat = tint(app, p, p.bg_base, Section::Chat);
    let mut page = *p;
    page.bg_base = rune::Color::TRANSPARENT;
    page.bg_deep = rune::Color::TRANSPARENT;
    page.layer1 = p.layer1.alpha(p.layer1.a * 0.92);
    page.code_bg = chat.mix(p.layer1, 0.15);
    page.inline_code_bg = chat.mix(p.layer1, 0.22);
    page
}

/// Settings is a page over the panels material, with denser cards inside it.
pub fn settings_palette(app: &App, p: &Pal) -> Pal {
    let state = get(app);
    if state.panels <= 0.0 {
        return *p;
    }
    let panel = tint(app, p, p.layer1, Section::Panels);
    let mut settings = *p;
    settings.bg_base = rune::Color::TRANSPARENT;
    settings.bg_deep = rune::Color::TRANSPARENT;
    settings.layer1 = p.layer1.alpha(p.layer1.a * 0.85);
    settings.code_bg = panel.mix(p.layer1, 0.10);
    settings
}

/// The palette inside a side/bottom panel. Pond clears the host's bg-base layers and gives cards
/// a denser layer-1 material, so file headers and code viewers do not punch opaque blocks through
/// the translucent panel (pond-desktop/src/styles.css, review/bottom token overrides).
pub fn panel_palette(app: &App, p: &Pal) -> Pal {
    let state = get(app);
    if state.right <= 0.0 {
        return *p;
    }
    let right = tint(app, p, p.bg_base, Section::Right);
    let mut panel = *p;
    panel.bg_base = rune::Color::TRANSPARENT;
    panel.bg_deep = rune::Color::TRANSPARENT;
    panel.layer1 = p.layer1.alpha(p.layer1.a * 0.55);
    panel.code_bg = right.mix(p.layer1, 0.15);
    panel
}

/// Where the page and side cards start. The shipped shell puts them 1 pt under the titlebar row,
/// which reads as one surface while the row and the window share `bg_deep`; with a plugin's
/// background showing through the gutters, that strip would be the only one not 8 pt, so the cards
/// keep the same gutter under the row as on their other sides. Unchanged while no plugin asks.
pub fn page_top(app: &App) -> f32 {
    let c = crate::view::chrome();
    if active(app) && c.row_h > 0.0 && !c.bottom { c.top().max(c.main_top() + if app.narrow() { 1.0 } else { 8.0 }) } else { c.top() }
}
