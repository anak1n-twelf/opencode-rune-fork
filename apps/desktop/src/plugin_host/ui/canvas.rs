//! `ui.canvas` (fork-only, contract 1.16): a pannable, zoomable viewport over a world of fixed size.
//!
//! The camera lives in the host, per plugin and node key, and is moved through the framework's live
//! values (`Live`): a drag, a wheel, a pinch or a zoom button changes the camera without re-running
//! the plugin's render. The props (the world size, the fit zoom, the reset key) reach the camera
//! once per render.
//!
//! Camera math, as the framework's canvas example: a world point `p` is drawn at
//! `c + (p - c) * zoom + pan`, where `c` is the world's centre.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use opencode_plugin_runtime::ui_nodes::rendering;
use rune::{Color, Drag, El, Live, LiveText, MagnifyEvent, Phase, PointerButton, Tx, WheelEvent, el, row, text};
use rune_luau::NodeArgs;

use crate::App;

const DEFAULT_MIN: f32 = 0.4;
const DEFAULT_MAX: f32 = 2.0;
/// Zoom factor per point of wheel delta: `exp(dy * WHEEL_ZOOM)`, as the original's `0.0014`.
const WHEEL_ZOOM: f32 = 0.0014;
const CONTROL: f32 = 26.0;

thread_local! {
    static CAMERAS: RefCell<HashMap<String, Rc<Camera>>> = RefCell::new(HashMap::new());
}

struct Camera {
    pan: Live<[f32; 2]>,
    zoom: Live<f32>,
    label: LiveText,
    state: RefCell<State>,
}

struct State {
    pan: [f32; 2],
    zoom: f32,
    /// The world size in points, from the latest render.
    content: [f32; 2],
    /// The viewport size in points, from the latest layout.
    viewport: [f32; 2],
    /// The zoom that fits the world, from the latest render.
    fit: f32,
    min: f32,
    max: f32,
    autofit: bool,
    /// The reader has panned or zoomed since the last reset.
    touched: bool,
    reset_key: Option<String>,
    /// The camera has been placed at least once since the last reset.
    placed: bool,
    pan_at_press: [f32; 2],
}

impl Camera {
    fn new() -> Self {
        Self {
            pan: Live::new([0.0, 0.0]),
            zoom: Live::new(1.0),
            label: LiveText::new("100%"),
            state: RefCell::new(State {
                pan: [0.0, 0.0],
                zoom: 1.0,
                content: [0.0, 0.0],
                viewport: [0.0, 0.0],
                fit: 1.0,
                min: DEFAULT_MIN,
                max: DEFAULT_MAX,
                autofit: false,
                touched: false,
                reset_key: None,
                placed: false,
                pan_at_press: [0.0, 0.0],
            }),
        }
    }

    /// Moves the camera to `pan` and `zoom`. `touch` marks a reader's move, which stops autofit.
    fn apply(&self, pan: [f32; 2], zoom: f32, touch: bool) {
        {
            let mut s = self.state.borrow_mut();
            s.pan = pan;
            s.zoom = zoom;
            if touch {
                s.touched = true;
            }
        }
        self.pan.set(pan);
        self.zoom.set(zoom);
        self.label.set(format!("{}%", (zoom * 100.0 + 0.5).floor() as i64));
    }

    /// Zooms to `zoom` (clamped) keeping the world point under viewport point `q` in place.
    fn zoom_about(&self, q: [f32; 2], zoom: f32, touch: bool) {
        let (pan, k, c, min, max) = {
            let s = self.state.borrow();
            (s.pan, s.zoom, [s.content[0] / 2.0, s.content[1] / 2.0], s.min, s.max)
        };
        let zoom = zoom.clamp(min, max);
        let p = [c[0] + (q[0] - c[0] - pan[0]) / k, c[1] + (q[1] - c[1] - pan[1]) / k];
        let next = [q[0] - c[0] - (p[0] - c[0]) * zoom, q[1] - c[1] - (p[1] - c[1]) * zoom];
        self.apply(next, zoom, touch);
    }

    /// Zooms about the viewport's centre, for the buttons.
    fn zoom_centre(&self, factor: f32) {
        let (vp, zoom) = {
            let s = self.state.borrow();
            (s.viewport, s.zoom)
        };
        self.zoom_about([vp[0] / 2.0, vp[1] / 2.0], zoom * factor, true);
    }

    /// Puts the whole world in view at the fit zoom, centred, and resumes autofit.
    fn fit(&self) {
        let (zoom, pan) = {
            let mut s = self.state.borrow_mut();
            s.touched = false;
            let zoom = s.fit;
            (zoom, [s.viewport[0] / 2.0 - s.content[0] / 2.0, s.viewport[1] / 2.0 - s.content[1] / 2.0])
        };
        self.apply(pan, zoom, false);
    }
}

fn with_camera<R>(id: &str, f: impl FnOnce(&Rc<Camera>) -> R) -> R {
    let cam = CAMERAS.with(|map| map.borrow_mut().entry(id.to_owned()).or_insert_with(|| Rc::new(Camera::new())).clone());
    f(&cam)
}

/// `ui.canvas`: the world is the children, `contentW` by `contentH` points, under the camera.
pub fn canvas(a: &mut NodeArgs) -> Result<El, String> {
    let plugin = rendering().map(|p| p.to_string()).unwrap_or_default();
    let key = a.string("key").unwrap_or_default().to_owned();
    let content = [a.number("contentW").unwrap_or(0.0) as f32, a.number("contentH").unwrap_or(0.0) as f32];
    let fit = a.number("fitZoom").unwrap_or(1.0) as f32;
    let autofit = a.flag("autofit");
    let min = a.number("minZoom").unwrap_or(DEFAULT_MIN as f64) as f32;
    let max = a.number("maxZoom").unwrap_or(DEFAULT_MAX as f64) as f32;
    let reset_key = a.string("resetKey").map(str::to_owned);
    let controls = a.flag("controls");
    let id = format!("{plugin}\u{1f}{key}");
    let children = std::mem::take(&mut a.children);

    let cam = with_camera(&id, |cam| {
        let fresh_reset = {
            let mut s = cam.state.borrow_mut();
            let fresh = s.reset_key != reset_key;
            if fresh {
                s.reset_key = reset_key.clone();
                s.touched = false;
                s.placed = false;
            }
            s.content = content;
            s.fit = fit;
            s.min = min;
            s.max = max;
            s.autofit = autofit;
            fresh
        };
        let auto = {
            let s = cam.state.borrow();
            !s.placed || (s.autofit && !s.touched)
        };
        if auto || fresh_reset {
            cam.fit();
        }
        cam.clone()
    });

    let world = el()
        .key("canvas-world")
        .size(content[0], content[1])
        .live_offset(&cam.pan)
        .live_scale(&cam.zoom)
        .children(children);

    let layout_cam = cam.clone();
    let mut viewport = el()
        .key("canvas-viewport")
        .clip_soft(0.0)
        .pointer_buttons([PointerButton::Middle])
        .on_layout_tx(move |_: &mut App, r: [f32; 4], tx: &mut Tx| {
            let changed = {
                let mut s = layout_cam.state.borrow_mut();
                let changed = s.viewport != [r[2], r[3]];
                s.viewport = [r[2], r[3]];
                changed
            };
            // The first layout with a viewport places the camera; later ones re-fit while autofit holds.
            let auto = {
                let s = layout_cam.state.borrow();
                !s.placed || (changed && s.autofit && !s.touched)
            };
            if auto {
                layout_cam.fit();
            }
            layout_cam.state.borrow_mut().placed = true;
            tx.live_only();
        })
        .child(world);

    let wheel_cam = cam.clone();
    viewport = viewport.on_wheel_any(move |e: WheelEvent, tx: &mut Tx| {
        let factor = (e.dy * WHEEL_ZOOM).exp();
        let zoom = wheel_cam.state.borrow().zoom * factor;
        wheel_cam.zoom_about([e.x, e.y], zoom, true);
        tx.live_only();
        true
    });

    let magnify_cam = cam.clone();
    viewport = viewport.on_magnify_any(move |e: MagnifyEvent, tx: &mut Tx| {
        let zoom = magnify_cam.state.borrow().zoom * (1.0 + e.delta);
        magnify_cam.zoom_about([e.x, e.y], zoom, true);
        tx.live_only();
        true
    });

    let drag_cam = cam.clone();
    viewport = viewport.on_drag_any(move |d: &mut Drag, tx: &mut Tx| {
        if d.phase == Phase::Down {
            let pan = drag_cam.state.borrow().pan;
            drag_cam.state.borrow_mut().pan_at_press = pan;
        }
        let (start, zoom) = {
            let s = drag_cam.state.borrow();
            (s.pan_at_press, s.zoom)
        };
        if d.cancelled() {
            drag_cam.apply(start, zoom, false);
        } else {
            let moved = d.dx != 0.0 || d.dy != 0.0;
            drag_cam.apply([start[0] + d.dx, start[1] + d.dy], zoom, moved);
        }
        tx.live_only();
    });

    if controls {
        viewport = viewport.child(controls_bar(&cam));
    }
    Ok(viewport)
}

/// The zoom cluster: out, the percentage, in, fit, pinned to the viewport's bottom right.
fn controls_bar(cam: &Rc<Camera>) -> El {
    let button = |label: &str, action: fn(&Camera)| {
        let cam = cam.clone();
        el()
            .w(CONTROL)
            .h(CONTROL)
            .radius(6.0)
            .hover(Color::WHITE.alpha(0.12))
            .on_press_tx_any(move |_: &mut Tx| action(&cam))
            .child(text(label))
    };
    let out = button("\u{2212}", |c| c.zoom_centre(1.0 / 1.2));
    let inc = button("+", |c| c.zoom_centre(1.2));
    let fit = button("\u{2922}", |c| c.fit());
    let label = el()
        .w(48.0)
        .h(CONTROL)
        .center()
        .child(text("100%").w_full().align(rune::Align::Center).font(rune::TextStyle::new(12.0, 440.0)).live_text(&cam.label));
    el().pin(None, None, Some(12.0), Some(12.0)).child(row().gap(4.0).child(out).child(label).child(inc).child(fit))
}
