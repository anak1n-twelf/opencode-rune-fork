//! Appearance: a plugin's complete shell material request.

use mlua::{FromLua, Lua, Table};
use std::rc::Rc;

use super::method;
use crate::plugin_host::cx::{self, Request};
use crate::plugin_host::vm::Vmx;

pub fn build(lua: &Lua, vmx: &Rc<Vmx>, name: &str, t: &Table) -> mlua::Result<()> {
    let p = vmx.half.id.clone();
    let q = p.clone();
    method(lua, t, "Apply", move |lua, value: mlua::Value| {
        let state: opencode_plugin_spec::AppearanceState = rune_luau::Data::from_lua(value, lua)?
            .decode()
            .map_err(|e| mlua::Error::runtime(format!("AppearanceState: {e}")))?;
        cx::ask(&q, Request::Appearance(state));
        Ok(())
    })?;
    method(lua, t, "Reset", move |_, ()| {
        cx::ask(&p, Request::AppearanceReset);
        Ok(())
    })?;
    let _ = name;
    Ok(())
}
