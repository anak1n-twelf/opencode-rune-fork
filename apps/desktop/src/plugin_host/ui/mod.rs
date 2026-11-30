//! Plugin UI: Luau surfaces, host nodes, editors, panels, widgets, and settings view.

pub(crate) mod canvas;
mod code_field;
mod code_node;
pub(crate) mod dnd;
pub(crate) mod editors;
pub(crate) mod nodes;
#[cfg(feature = "office")]
mod office_nodes;
pub mod panels;
pub(crate) mod prompt_dialog;
pub mod slots;
pub(crate) mod split_pane;
pub(crate) mod surface;
pub mod surfaces;
pub mod titlebar_pill;
pub(crate) mod tooltip;
pub(crate) mod view;
thread_local! {
    /// The contextual palette a plugin surface is rendering into. Native plugin nodes read this
    /// instead of resolving a fresh opaque palette.
    static PALETTE: std::cell::RefCell<Option<crate::palette::Pal>> = const { std::cell::RefCell::new(None) };
}

pub(crate) fn with_palette<R>(palette: crate::palette::Pal, render: impl FnOnce() -> R) -> R {
    let previous = PALETTE.with(|p| p.borrow_mut().replace(palette));
    let result = render();
    PALETTE.with(|p| *p.borrow_mut() = previous);
    result
}

pub(crate) fn palette(default: crate::palette::Pal) -> crate::palette::Pal {
    PALETTE.with(|p| p.borrow().unwrap_or(default))
}

pub(crate) mod virtual_list;
