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

## Backgrounds: a wallpaper or a living pond

The `window.background` slot is one layer behind the shell. Its props carry the window's
`width` and `height` in points, so a plugin sizes what it paints without reading the window
itself, and the slot is re-rendered when the window resizes. Because the shell's own fill is
`TRANSPARENT` while the appearance is active, whatever the slot paints shows through every
surface, including the 8 pt gutters around the page card.

### A wallpaper

1. `System:PickFileAsync(title, { "png", "jpg", "jpeg", "webp", "gif", "bmp" })` yields and
   returns `{ path, size, error }`. Cancelling is a nil path, not an error.
2. The absolute path goes into the plugin's prefs (`Store:Value("prefs", ...)`), so the wallpaper
   survives a restart without copying the file into the plugin folder.
3. `Images:LoadLocal(path)` reads it off the UI thread, absolute paths only, ordinary files up to
   16 MiB. The same path is the same image.
4. The slot draws a clipped box at the window size with `ui.image{ fit = "cover" }`, plus a
   `bg-base` box at `dim/100` (30% by default) so text stays readable over a bright photo.
   Removing the file returns to the pond, as Desktop does.

### The pond

The koi and sharks are not drawn per frame. They are pre-rendered transparent PNG sequences:
12 frames per koi breed (kohaku, sanke, tancho) and 8 per shark species (classic, hammerhead,
greathammer, mako, thresher, tiger, zebra, nurse), 100 frames and under a megabyte in total. They
come from Pond's original `pond.js` and `ascii-sharks.js` engines, and
`assets/manifest.json` records each cropped frame. The plugin only composes them: one pinned box
per creature, one rotated image inside it, over a black or white base with a subtle grid at 75%
opacity for depth.

Each creature's state is seeded once from a deterministic hash of its index, then every frame is a
pure function of `System:Now()`:

- `x = wrap(startX + now * speed + margin, span) - margin` — constant speed, wrapping around the
  window with a margin so nothing pops at the edge;
- `y = baseY + sin(now * frequency + phase) * height * vertical` — the swim path;
- `heading = direction + sin(now * frequency * 0.63 + phase) * turn` — the body follows the path,
  fed to `ui.image.rotation` (new in 1.15);
- `frame = floor(now * fps + frameOffset) % frames` — 10 fps for sharks, 8 for koi.

Because everything derives from the wall clock, the animation is frame-rate independent and keeps
no per-frame state: a dropped frame simply draws a later position. Depth is simulated with size,
opacity (`strength * (0.52 + depth * 0.48)`) and vertical amplitude, so far creatures move less
and read dimmer.

The render is memoized with `view:Memo("pond-background", version, ...)`, where the version is
`prefs version : tick : width : height : mode : dark`. The 10 Hz tick exists only to bump that
version for the animated modes, so a static wallpaper costs nothing between resizes. Width and
height are floored to integers so subpixel churn does not invalidate the memo.

## Plugin side

- `AddSlot("window.background")` is only added when the host reports contract 1.15 or newer;
  older hosts get no background layer instead of a broken one.
- Settings sliders call `appearance:Apply{...}`; `ctx.Disposing` calls `appearance:Reset()`, so
  a hot reload or unload restores the shipped opaque shell.
- `System:PickFileAsync` + `Images:LoadLocal` for picking a wallpaper, with the size budget and
  the decoded-off-thread guarantee above.
- Popovers set `surface = true`, so the host draws the card and material instead of the plugin
  faking a near-opaque frame.
- One wordmark slot at a time: `window.draft.wordmark` is a *replacement* (any contribution, even
  an empty node, hides the shipped logo), `window.draft.wordmark.above` draws over it.

## Cost

Backdrop blur is a per-surface blur of what is behind it, and the background layer redraws with
the window. A static wallpaper + blur <= 18 is the cheap path; the animated modes tick at 10 Hz
and draw a handful of rotated images, which is nothing on a 5080 at 240 Hz. The frames themselves
are decoded once per path and shared by the image cache.

## Where the code is

- `apps/desktop/src/plugin_host/appearance.rs` — state, tint math, palette rewrites, blur floors.
- `crates/opencode-ui/src/style.rs` — composer/overlay/header materials, `glass_edges`.
- `apps/desktop/src/shell/view/{mod,sidebar,header,titlebar}.rs` — one layer per surface, gutters,
  header frost.
- `crates/opencode-plugin-spec/contract.json` — `AppearanceState`, `Appearance`,
  `AppearanceSection`, `window.background`, `surface`, `System:PickFileAsync`,
  `Images:LoadLocal`, `UiImageProps.rotation`, `ui.slider`.
- Pond, the plugin this was built with: `background.luau` (the slot), `creatures.luau` (motion and
  frames), `prefs.luau` (clamped settings), `init.luau` (appearance wiring and wallpaper picking).
