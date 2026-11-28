// SPDX-License-Identifier: GPL-3.0-or-later

//! Anonymous counts for the web build (docs/client.md 11): a handful of
//! named events passed to the page's `acsCount`, which sends them to
//! GoatCounter. Only the event name goes: never a file name, an
//! adventure's text, a save or anything typed. The native build counts
//! nothing, and the page itself sends nothing on a local host, with Do
//! Not Track or Global Privacy Control set, or with no site code.

/// Counts `event`, a fixed name such as `open/c64` or `won`.
pub fn event(event: &str) {
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::JsCast as _;
        let Some(window) = web_sys::window() else { return };
        let Ok(f) = js_sys::Reflect::get(&window, &"acsCount".into()) else {
            return;
        };
        if let Ok(f) = f.dyn_into::<js_sys::Function>() {
            let _ = f.call1(&wasm_bindgen::JsValue::NULL, &event.into());
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = event;
}

/// The event for an opened file: its format, from the name and size the
/// loader goes by, never the name itself.
pub fn open_event(name: &str, bytes: &[u8]) -> &'static str {
    if acs_bundle::is_bundle(name, bytes) {
        return "open/advx";
    }
    match crate::load::guess_platform(name, bytes.len()) {
        acs_core::Platform::C64 => "open/c64",
        acs_core::Platform::Amiga => "open/amiga",
        acs_core::Platform::Pc => "open/pc",
    }
}

/// After the console's panic hook, counts a panic by where it happened
/// (`panic/src/views/walk.rs:123`); the message is left out, since it can
/// hold a file's name or contents.
#[cfg(target_arch = "wasm32")]
pub fn panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        previous(info);
        let at = info
            .location()
            .map(|l| panic_event(l.file(), l.line()))
            .unwrap_or_else(|| "panic/unknown".into());
        event(&at);
    }));
}

/// A panic's event: the source file from its last `src/` on (or its
/// name alone), never the full path, which can name the builder's
/// folders (a dependency's file is an absolute path).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn panic_event(file: &str, line: u32) -> String {
    let file = file.replace('\\', "/");
    let short = match file.rfind("src/") {
        Some(i) => &file[i..],
        None => file.rsplit('/').next().unwrap_or(&file),
    };
    format!("panic/{short}:{line}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panics_place_keeps_no_folders() {
        assert_eq!(
            panic_event("crates/acs-viewer/src/views/walk.rs", 12),
            "panic/src/views/walk.rs:12"
        );
        assert_eq!(
            panic_event("/home/me/.cargo/registry/src/index/egui-0.37.0/src/lib.rs", 3),
            "panic/src/lib.rs:3"
        );
        assert_eq!(
            panic_event("C:\\Users\\me\\x\\src\\main.rs", 4),
            "panic/src/main.rs:4"
        );
        assert_eq!(panic_event("/abs/path/build.rs", 5), "panic/build.rs:5");
    }
}
