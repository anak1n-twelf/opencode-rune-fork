# How the transparent shell works

Status: implemented on this branch. Contract 1.15 (`Appearance` + `window.background`), on top
of the shell work up to 1.16.

A plugin can draw anything, but it cannot make the shell see-through. Every surface paints an
opaque fill from the palette: `bg_deep` for the window and the rail, `bg_base` for the page,
`layer1` for menus. Paint a wallpaper behind the window and the shell covers it.

So "transparent background" is not a plugin trick. The host has to stop painting, and hand the
plugin a contract for *how much* of each surface goes clear.

## Two primitives

1. **`window.background`** — a slot behind the whole shell. Its props carry the window's
   `width` and `height` in points. A plugin paints a wallpaper image or animated frames there.
2. **`Appearance` service** — `Apply(state)` / `Reset()`:

```lua
appearance:Apply({
  sidebar = 70,   -- sidebar + titlebar row
  chat = 25,      -- conversation / home page
  composer = 45,  -- prompt composer
  right = 45,     -- side and bottom panels
  panels = 15,    -- menus, dialogs, settings
  blur = 18,      -- backdrop blur, points
  glass = true,   -- rim + highlight edges
})
```

Five independent sliders, one blur, one glass toggle. Percentages 0-100, blur 0-40 pt, all
clamped host-side.

Per surface, not one global opacity, because the readable amount differs: the sidebar is rows and
whitespace and can go to 70-90%; the chat needs to stay near 25% or text loses contrast; menus
float over moving art and need the least.

## Host side: one material layer per surface

The rule is **one tinted layer, never two**. Two translucent layers compound and you get muddy
greys. Concretely:

- `window_fill()` returns `TRANSPARENT` while any slider is above zero, and the shipped
  `bg_deep` otherwise. That is the switch: all sliders at zero restores the app pixel for pixel.
- Every tint is `base.alpha(base.a * (1 - amount))`. Light theme scales the amount by 0.60-0.75 so
  it does not turn into milk.
- `frame_fill()` gives the titlebar row and the sidebar the *same* colour, from one band. The row
  itself is transparent and the band carries fill + backdrop blur. Before that the row painted
  `bg_deep` over the band's tinted layer, so the top bar stayed opaque above a translucent menu.
- The sidebar's material is pinned to the aside's laid-out width (it reaches 8 pt into the gutter)
  so nothing moves during the slide animation. A `cutout_circle` fillet at the inner corner makes
  the L where the row meets the menu read as one surface curving into the gutter.
- `page_top()` keeps the 8 pt gutter under the titlebar while a plugin is active. Otherwise that
  strip is the only one at 1 pt and the wallpaper leaks through a hairline.

## The details that made it look right

**Header frost, no tint.** The session header used to fade the timeline under its bottom edge.
While chat is see-through it is now `TRANSPARENT` + `backdrop_blur(max(blur, 16))`: content
scrolls *behind* the bar instead of vanishing. No second tint, because the page already paints the
conversation colour and tinting again darkens the bar against the page.

**Floors for readability.** Menus and dialogs keep at least 18 pt of blur even with the slider at
zero (Pond's CSS keeps 18 px); the header keeps 16. A slider at zero then reads as glass, not a
hole.

**Inner palettes, not just outer fills.** Clearing `bg_deep` alone leaves nested surfaces punching
opaque rectangles through the material. So the host rewrites the palette it hands down: the page
clears `bg_base`/`bg_deep`, keeps `layer1` at 92%, and mixes `code_bg` from the chat tint;
settings keep `layer1` at 85%; the side panel at 55%. Sticky headers, message blocks and code
viewers follow the outer material instead of cutting holes in it.

**Glass edges.** `glass_edges()` is an inset ring (text at 7-14% alpha) plus a 1 pt inset top
highlight (6% in dark, 65% white in light). That is what turns a flat translucent rectangle into a
pane.

## Plugin side

- `AddSlot("window.background")` draws the wallpaper (`Images:LoadLocal` for a native image) or
  the animated ASCII koi/sharks, recomposed at 10 Hz.
- Settings sliders call `appearance:Apply{...}`; `ctx.Disposing` calls `appearance:Reset()`, so
  a hot reload or unload restores the shipped opaque shell.
- Contract gating: `has115` reads `ctx.contract`; on older hosts the plugin runs without the
  service and falls back to its own frame.
- `System:PickFileAsync` + `Images:LoadLocal` for picking a wallpaper: absolute path, 16 MiB cap,
  decoded off the UI thread.
- Popovers set `surface = true`, so the host draws the card and material instead of the plugin
  faking a near-opaque frame.
- One wordmark slot at a time: `window.draft.wordmark` is a *replacement* (any contribution, even
  an empty node, hides the shipped logo), `window.draft.wordmark.above` draws over it.

## Cost

Backdrop blur is a per-surface blur of what is behind it, and the background layer redraws with
the window. Static wallpaper + blur <= 18 is the cheap path; the animated modes tick at 10 Hz. On a
5080 at 240 Hz it is invisible.

## Where the code is

- `apps/desktop/src/plugin_host/appearance.rs` — state, tint math, palette rewrites, blur floors.
- `crates/opencode-ui/src/style.rs` — composer/overlay/header materials, `glass_edges`.
- `apps/desktop/src/shell/view/{mod,sidebar,header,titlebar}.rs` — one layer per surface, gutters,
  header frost.
- `crates/opencode-plugin-spec/contract.json` — `AppearanceState`, `Appearance`,
  `AppearanceSection`, `window.background`, `surface`, `System:PickFileAsync`,
  `Images:LoadLocal`.
