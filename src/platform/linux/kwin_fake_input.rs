//! KDE Plasma `org_kde_kwin_fake_input` paste backend.
//!
//! KWin 6.8+ exposes the fake-input protocol with `keyboard_key`. Unlike
//! `wtype`, it does not depend on `zwp_virtual_keyboard_manager_v1`, and unlike
//! the RemoteDesktop portal it needs no session or user consent. We send an
//! evdev Ctrl+V chord using keycodes resolved from the user's active XKB
//! layout so non-QWERTY layouts paste the right physical key.

use wayland_client::protocol::{wl_keyboard, wl_registry, wl_seat};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, WEnum};
use wayland_protocols_plasma::fake_input::client::org_kde_kwin_fake_input::OrgKdeKwinFakeInput;
use xkbcommon::xkb;

const KEYBOARD_KEY_VERSION: u32 = 4;
const MAX_FAKE_INPUT_VERSION: u32 = 5;
const MAX_SEAT_VERSION: u32 = 7;

// Linux evdev keycodes (linux/input-event-codes.h).
const KEY_LEFTCTRL: u32 = 29;
const KEY_LEFTSHIFT: u32 = 42;
const KEY_V: u32 = 47;
const EVDEV_OFFSET: u32 = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PasteChord {
    control: u32,
    shift: u32,
    key: u32,
}

const DEFAULT_CHORD: PasteChord = PasteChord {
    control: KEY_LEFTCTRL,
    shift: KEY_LEFTSHIFT,
    key: KEY_V,
};

#[derive(Clone, Copy, Debug)]
struct Global {
    name: u32,
    version: u32,
}

#[derive(Default)]
struct PasteState {
    fake_input: Option<Global>,
    seat: Option<Global>,
    keyboard_created: bool,
    keymap: Option<xkb::Keymap>,
    group: u32,
}

impl Dispatch<wl_registry::WlRegistry, ()> for PasteState {
    fn event(
        state: &mut Self,
        _: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
        {
            if interface == "org_kde_kwin_fake_input" {
                state.fake_input = Some(Global { name, version });
            } else if interface == "wl_seat" {
                state.seat = Some(Global { name, version });
            }
        }
    }
}

impl Dispatch<OrgKdeKwinFakeInput, ()> for PasteState {
    fn event(
        _: &mut Self,
        _: &OrgKdeKwinFakeInput,
        _: <OrgKdeKwinFakeInput as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for PasteState {
    fn event(
        state: &mut Self,
        seat: &wl_seat::WlSeat,
        event: wl_seat::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(capabilities),
        } = event
        {
            let has_keyboard = capabilities.contains(wl_seat::Capability::Keyboard);
            eprintln!("mestlauch[paste/kwin]: seat capabilities keyboard={has_keyboard}");
            if has_keyboard && !state.keyboard_created {
                state.keyboard_created = true;
                seat.get_keyboard(qh, ());
            }
        }
    }
}

impl Dispatch<wl_keyboard::WlKeyboard, ()> for PasteState {
    fn event(
        state: &mut Self,
        _: &wl_keyboard::WlKeyboard,
        event: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_keyboard::Event::Keymap {
                format: WEnum::Value(wl_keyboard::KeymapFormat::XkbV1),
                fd,
                size,
            } => {
                eprintln!("mestlauch[paste/kwin]: received keymap size={size}");
                if size == 0 {
                    return;
                }
                let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
                // SAFETY: the compositor sent a valid read-only keymap fd of `size` bytes.
                match unsafe {
                    xkb::Keymap::new_from_fd(
                        &context,
                        fd,
                        size as usize,
                        xkb::KEYMAP_FORMAT_TEXT_V1,
                        xkb::KEYMAP_COMPILE_NO_FLAGS,
                    )
                } {
                    Ok(Some(keymap)) => {
                        eprintln!("mestlauch[paste/kwin]: keymap compiled");
                        state.keymap = Some(keymap);
                    }
                    Ok(None) => {
                        eprintln!("mestlauch[paste/kwin]: keymap compiled to none");
                    }
                    Err(error) => {
                        eprintln!("mestlauch[paste/kwin]: could not read Wayland keymap: {error}");
                    }
                }
            }
            wl_keyboard::Event::Modifiers { group, .. } => {
                eprintln!("mestlauch[paste/kwin]: keyboard modifiers group={group}");
                state.group = group;
            }
            _ => {}
        }
    }
}

pub fn paste_ctrl_v() -> Result<(), String> {
    eprintln!("mestlauch[paste/kwin]: connecting to Wayland display");
    let connection = Connection::connect_to_env()
        .map_err(|error| format!("could not connect to the Wayland display: {error}"))?;
    let mut queue = connection.new_event_queue::<PasteState>();
    let qh = queue.handle();
    let registry = connection.display().get_registry(&qh, ());
    let mut state = PasteState::default();
    queue
        .roundtrip(&mut state)
        .map_err(|error| format!("could not query Wayland globals: {error}"))?;
    eprintln!(
        "mestlauch[paste/kwin]: globals fake_input={:?} seat={:?}",
        state.fake_input, state.seat
    );

    let fake_input_global = state
        .fake_input
        .ok_or_else(|| "KWin fake input protocol is unavailable".to_string())?;
    if fake_input_global.version < KEYBOARD_KEY_VERSION {
        return Err(format!(
            "KWin fake input protocol version {} is too old (need {KEYBOARD_KEY_VERSION})",
            fake_input_global.version
        ));
    }
    let bound_version = fake_input_global.version.min(MAX_FAKE_INPUT_VERSION);
    let fake_input =
        registry.bind::<OrgKdeKwinFakeInput, _, _>(fake_input_global.name, bound_version, &qh, ());
    eprintln!("mestlauch[paste/kwin]: bound org_kde_kwin_fake_input v{bound_version}");

    if let Some(seat_global) = state.seat {
        let _seat = registry.bind::<wl_seat::WlSeat, _, _>(
            seat_global.name,
            seat_global.version.min(MAX_SEAT_VERSION),
            &qh,
            (),
        );
        match queue.roundtrip(&mut state) {
            Ok(_) if state.keyboard_created => match queue.roundtrip(&mut state) {
                Ok(_) => eprintln!("mestlauch[paste/kwin]: keyboard keymap roundtrips done"),
                Err(error) => eprintln!("mestlauch[paste/kwin]: keymap roundtrip failed: {error}"),
            },
            Ok(_) => eprintln!("mestlauch[paste/kwin]: seat has no keyboard capability"),
            Err(error) => eprintln!("mestlauch[paste/kwin]: seat roundtrip failed: {error}"),
        }
    } else {
        eprintln!("mestlauch[paste/kwin]: no wl_seat global, using default chord");
    }

    let chord = chord_for_keymap(state.keymap.as_ref(), state.group);
    eprintln!(
        "mestlauch[paste/kwin]: injecting chord={:?} keymap={} layout_group={}",
        chord,
        if state.keymap.is_some() {
            "loaded"
        } else {
            "fallback"
        },
        state.group
    );
    fake_input.authenticate(
        "Mestlaunch".to_string(),
        "Paste into the active window".to_string(),
    );
    let pressed = u32::from(wl_keyboard::KeyState::Pressed);
    let released = u32::from(wl_keyboard::KeyState::Released);
    fake_input.keyboard_key(chord.control, pressed);
    fake_input.keyboard_key(chord.key, pressed);
    fake_input.keyboard_key(chord.key, released);
    fake_input.keyboard_key(chord.control, released);
    queue
        .roundtrip(&mut state)
        .map_err(|error| format!("could not inject paste through KWin: {error}"))?;
    eprintln!("mestlauch[paste/kwin]: keyboard events flushed");
    Ok(())
}

fn chord_for_keymap(keymap: Option<&xkb::Keymap>, group: u32) -> PasteChord {
    let Some(keymap) = keymap else {
        return DEFAULT_CHORD;
    };
    PasteChord {
        control: evdev_typing_key(keymap, xkb::keysyms::KEY_Control_L, group)
            .unwrap_or(KEY_LEFTCTRL),
        shift: evdev_typing_key(keymap, xkb::keysyms::KEY_Shift_L, group).unwrap_or(KEY_LEFTSHIFT),
        key: evdev_typing_key(keymap, xkb::keysyms::KEY_v, group).unwrap_or(KEY_V),
    }
}

fn evdev_typing_key(keymap: &xkb::Keymap, keysym: u32, preferred_group: u32) -> Option<u32> {
    let lookup = |group: u32| {
        (keymap.min_keycode().raw()..=keymap.max_keycode().raw()).find_map(|raw| {
            let key = xkb::Keycode::new(raw);
            let syms = keymap.key_get_syms_by_level(key, group, 0);
            (syms.len() == 1 && syms[0].raw() == keysym).then(|| raw.saturating_sub(EVDEV_OFFSET))
        })
    };
    lookup(preferred_group).or_else(|| {
        (0..keymap.num_layouts())
            .filter(|group| *group != preferred_group)
            .find_map(lookup)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keymap(layout: &str, variant: &str) -> xkb::Keymap {
        let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
        xkb::Keymap::new_from_names(
            &context,
            "evdev",
            "pc105",
            layout,
            variant,
            None,
            xkb::KEYMAP_COMPILE_NO_FLAGS,
        )
        .expect("test keymap compiles")
    }

    #[test]
    fn missing_keymap_falls_back_to_evdev_qwerty_codes() {
        assert_eq!(chord_for_keymap(None, 0), DEFAULT_CHORD);
        assert_eq!(DEFAULT_CHORD.key, KEY_V);
    }

    #[test]
    fn us_keymap_resolves_ctrl_and_v() {
        let keymap = keymap("us", "");
        let chord = chord_for_keymap(Some(&keymap), 0);
        assert_eq!(chord.control, KEY_LEFTCTRL);
        assert_eq!(chord.key, KEY_V);
    }

    #[test]
    fn dvorak_keymap_uses_the_key_that_types_v() {
        let keymap = keymap("us", "dvorak");
        let chord = chord_for_keymap(Some(&keymap), 0);
        assert_eq!(chord.control, KEY_LEFTCTRL);
        assert_ne!(chord.key, KEY_V);
        let syms = keymap.key_get_syms_by_level(xkb::Keycode::new(chord.key + EVDEV_OFFSET), 0, 0);
        assert_eq!(syms.len(), 1);
        assert_eq!(syms[0].raw(), xkb::keysyms::KEY_v);
    }

    #[test]
    fn unknown_layout_preferred_group_falls_back_to_another_group() {
        let keymap = keymap("us,us", "dvorak,");
        let chord = chord_for_keymap(Some(&keymap), 1);
        assert_eq!(chord.key, KEY_V);
    }
}
