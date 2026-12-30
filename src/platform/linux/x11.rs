use x11rb::connection::Connection;
use x11rb::protocol::xproto::{self, Atom, ConnectionExt as _, Window};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

pub(crate) fn connect() -> Result<RustConnection, String> {
    RustConnection::connect(None)
        .map(|(connection, _screen)| connection)
        .map_err(|error| format!("could not connect to X11: {error}"))
}

pub(crate) fn root(conn: &RustConnection) -> Window {
    conn.setup()
        .roots
        .first()
        .map(|screen| screen.root)
        .unwrap_or(x11rb::NONE)
}

pub(crate) fn intern(conn: &RustConnection, name: &str) -> Result<Atom, String> {
    conn.intern_atom(false, name.as_bytes())
        .map_err(|error| error.to_string())?
        .reply()
        .map(|reply| reply.atom)
        .map_err(|error| error.to_string())
}

pub(crate) fn intern_many(conn: &RustConnection, names: &[&str]) -> Result<Vec<Atom>, String> {
    let cookies = names
        .iter()
        .map(|name| {
            conn.intern_atom(false, name.as_bytes())
                .map_err(|error| error.to_string())
        })
        .collect::<Result<Vec<_>, _>>()?;
    cookies
        .into_iter()
        .map(|cookie| {
            cookie
                .reply()
                .map(|reply| reply.atom)
                .map_err(|error| error.to_string())
        })
        .collect()
}

pub(crate) fn get_property_raw(
    conn: &RustConnection,
    delete: bool,
    window: Window,
    property: Atom,
    type_: impl Into<Atom>,
    long_length: u32,
) -> Result<Option<(Atom, u8, Vec<u8>)>, String> {
    let reply = conn
        .get_property(false, window, property, type_, 0, long_length)
        .map_err(|error| error.to_string())?
        .reply()
        .map_err(|error| error.to_string())?;
    if reply.type_ == x11rb::NONE as Atom || reply.format == 0 {
        return Ok(None);
    }
    if delete {
        let _ = conn
            .delete_property(window, property)
            .map_err(|error| error.to_string())?
            .check();
    }
    Ok(Some((reply.type_, reply.format, reply.value)))
}

pub(crate) fn get_property_32(
    conn: &RustConnection,
    delete: bool,
    window: Window,
    property: Atom,
    type_: impl Into<Atom>,
) -> Result<Option<Vec<u32>>, String> {
    let Some((_, format, value)) = get_property_raw(conn, delete, window, property, type_, 1024)?
    else {
        return Ok(None);
    };
    if format != 32 {
        return Ok(None);
    }
    Ok(Some(
        value
            .chunks_exact(4)
            .map(|chunk| u32::from_ne_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
            .collect(),
    ))
}

pub(crate) fn change_property_32(
    conn: &RustConnection,
    window: Window,
    property: Atom,
    type_: impl Into<Atom>,
    values: &[u32],
) -> Result<(), String> {
    let type_atom: Atom = type_.into();
    conn.change_property32(
        xproto::PropMode::REPLACE,
        window,
        property,
        type_atom,
        values,
    )
    .map_err(|error| error.to_string())?
    .check()
    .map_err(|error| error.to_string())
}

pub(crate) fn send_client_message(
    conn: &RustConnection,
    target: Window,
    event: xproto::ClientMessageEvent,
) -> Result<(), String> {
    conn.send_event(
        false,
        target,
        xproto::EventMask::SUBSTRUCTURE_REDIRECT | xproto::EventMask::SUBSTRUCTURE_NOTIFY,
        event,
    )
    .map_err(|error| error.to_string())?
    .check()
    .map_err(|error| error.to_string())?;
    conn.flush().map_err(|error| error.to_string())
}

pub(crate) fn is_wayland_session() -> bool {
    std::env::var_os("WAYLAND_DISPLAY")
        .map(|value| !value.is_empty())
        .unwrap_or(false)
}
