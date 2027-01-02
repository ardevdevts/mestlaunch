use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{self, Atom, AtomEnum, ConnectionExt as _, EventMask, Window};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

use crate::core::clipboard::{ClipboardPayload, fingerprint_files, fingerprint_image, fnv1a};

use super::x11;
use super::{agent_dry_run, find_program, uri};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Backend {
    Wayland,
    X11,
}

fn wayland_tools() -> Option<(PathBuf, PathBuf)> {
    let copy = find_program("wl-copy")?;
    let paste = find_program("wl-paste")?;
    Some((copy, paste))
}

fn has_wayland_display() -> bool {
    std::env::var_os("WAYLAND_DISPLAY")
        .map(|value| !value.is_empty())
        .unwrap_or(false)
}

fn has_x11_display() -> bool {
    std::env::var_os("DISPLAY")
        .map(|value| !value.is_empty())
        .unwrap_or(false)
}

fn backend() -> Result<Backend, String> {
    if has_wayland_display() && wayland_tools().is_some() {
        return Ok(Backend::Wayland);
    }
    if has_x11_display() {
        return Ok(Backend::X11);
    }
    if has_wayland_display() {
        return Err(
            "Wayland clipboard requires wl-clipboard (install wl-clipboard for wl-copy and wl-paste)"
                .to_string(),
        );
    }
    Err("no clipboard backend available (needs a Wayland session with wl-clipboard or an X11 display)"
        .to_string())
}

#[cfg(test)]
fn payload_fingerprint(payload: &ClipboardPayload) -> String {
    match payload {
        ClipboardPayload::Text { text, html, rtf } => {
            let mut bytes = Vec::new();
            bytes.extend_from_slice(text.as_bytes());
            if let Some(html) = html {
                bytes.push(0);
                bytes.extend_from_slice(html.as_bytes());
            }
            if let Some(rtf) = rtf {
                bytes.push(0);
                bytes.extend_from_slice(rtf.as_bytes());
            }
            format!("text:{:016x}", fnv1a(&bytes))
        }
        ClipboardPayload::Image { fingerprint, .. } => fingerprint.clone(),
        ClipboardPayload::Files(files) => fingerprint_files(files),
    }
}

pub fn copy_to_clipboard(text: &str) -> Result<(), String> {
    if agent_dry_run("clipboard copy", &format!("{} chars", text.chars().count())) {
        return Ok(());
    }
    write_inner(&ClipboardPayload::Text {
        text: text.to_string(),
        html: None,
        rtf: None,
    })
}

pub fn read_clipboard(ignore_confidential: bool) -> Result<Option<ClipboardPayload>, String> {
    if crate::runtime::is_agent() {
        return Ok(None);
    }
    match backend()? {
        Backend::Wayland => read_wayland(ignore_confidential),
        Backend::X11 => read_x11(ignore_confidential),
    }
}

pub fn write_clipboard(payload: &ClipboardPayload) -> Result<(), String> {
    let detail = match payload {
        ClipboardPayload::Text { text, .. } => format!("{} chars", text.chars().count()),
        ClipboardPayload::Image { width, height, .. } => format!("{width}x{height} image"),
        ClipboardPayload::Files(files) => format!("{} files", files.len()),
    };
    if agent_dry_run("clipboard write", &detail) {
        return Ok(());
    }
    write_inner(payload)
}

fn write_inner(payload: &ClipboardPayload) -> Result<(), String> {
    match backend()? {
        Backend::Wayland => {
            let result = write_wayland(payload);
            if result.is_ok() {
                set_last_wayland_write(Some(wayland_payload_signature(payload)));
            }
            result
        }
        Backend::X11 => write_x11(payload),
    }
}

fn last_wayland_write() -> &'static Mutex<Option<(String, Instant)>> {
    static LAST_WRITE: OnceLock<Mutex<Option<(String, Instant)>>> = OnceLock::new();
    LAST_WRITE.get_or_init(|| Mutex::new(None))
}

fn set_last_wayland_write(signature: Option<String>) {
    if let Ok(mut guard) = last_wayland_write().lock() {
        *guard = signature.map(|signature| (signature, Instant::now()));
    }
}

fn take_matching_wayland_write(current: Option<&str>) -> bool {
    let Ok(mut guard) = last_wayland_write().lock() else {
        return false;
    };
    let Some((expected, at)) = guard.as_ref() else {
        return false;
    };
    if current == Some(expected.as_str()) {
        *guard = None;
        return true;
    }
    if at.elapsed() > Duration::from_secs(2) {
        *guard = None;
    }
    false
}

pub fn consume_self_write(payload: &ClipboardPayload) -> bool {
    take_matching_wayland_write(Some(&wayland_payload_signature(payload)))
}

fn wayland_payload_signature(payload: &ClipboardPayload) -> String {
    match payload {
        ClipboardPayload::Text { text, .. } => {
            format!("text:{:016x}", fnv1a(text.as_bytes()))
        }
        ClipboardPayload::Image { png, .. } => format!("image:{:016x}", fnv1a(png)),
        ClipboardPayload::Files(files) => fingerprint_files(files),
    }
}

// ---------------------------------------------------------------------------
// Wayland (wl-clipboard)

fn wl_copy_stderr_file() -> Result<std::fs::File, String> {
    static NEXT_LOG: AtomicU64 = AtomicU64::new(0);
    let id = NEXT_LOG.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!(
        "mestlauch-wl-copy-{}-{id}.stderr",
        std::process::id()
    ));
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(true)
        .open(&path)
        .map_err(|error| format!("could not prepare wl-copy log: {error}"))?;
    let _ = std::fs::remove_file(&path);
    Ok(file)
}

fn run_wl_copy(mime: Option<&str>, bytes: &[u8]) -> Result<(), String> {
    let (wl_copy, _) = wayland_tools().ok_or_else(|| "wl-copy is not installed".to_string())?;
    run_wl_copy_program(&wl_copy, mime, bytes)
}

fn run_wl_copy_program(
    wl_copy: &Path,
    mime: Option<&str>,
    bytes: &[u8],
) -> Result<(), String> {
    let mut command = Command::new(wl_copy);
    if let Some(mime) = mime {
        command.arg("--type").arg(mime);
    }
    // wl-copy forks a background daemon that serves the clipboard. It inherits
    // stderr, so capturing stderr through a pipe and waiting for EOF would
    // block until the clipboard is taken over. A regular file avoids that while
    // still preserving any error output from the parent process.
    let mut stderr_file = wl_copy_stderr_file()?;
    let child_stderr = stderr_file
        .try_clone()
        .map_err(|error| format!("could not prepare wl-copy log: {error}"))?;
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::from(child_stderr));
    let mut child = command
        .spawn()
        .map_err(|error| format!("could not start wl-copy: {error}"))?;
    let write_result = match child.stdin.take() {
        Some(mut stdin) => stdin.write_all(bytes),
        None => Ok(()),
    };
    let status = child
        .wait()
        .map_err(|error| format!("wl-copy failed: {error}"))?;
    if status.success() {
        return match write_result {
            Ok(()) => Ok(()),
            Err(error) => Err(format!("could not write clipboard data: {error}")),
        };
    }
    let mut stderr = Vec::new();
    let _ = stderr_file.seek(SeekFrom::Start(0));
    let _ = stderr_file.read_to_end(&mut stderr);
    let stderr = String::from_utf8_lossy(&stderr);
    let detail = stderr.trim();
    Err(if detail.is_empty() {
        format!("wl-copy failed ({status})")
    } else {
        format!("wl-copy failed: {detail}")
    })
}

fn run_wl_paste(mime: Option<&str>) -> Result<Option<Vec<u8>>, String> {
    let (_, wl_paste) = wayland_tools().ok_or_else(|| "wl-paste is not installed".to_string())?;
    let mut command = Command::new(&wl_paste);
    command.arg("--no-newline");
    if let Some(mime) = mime {
        command.arg("--type").arg(mime);
    }
    command.stdin(Stdio::null()).stderr(Stdio::null());
    let output = command
        .output()
        .map_err(|error| format!("could not start wl-paste: {error}"))?;
    if output.status.success() {
        Ok(Some(output.stdout))
    } else {
        Ok(None)
    }
}

fn wl_list_types() -> Result<Vec<String>, String> {
    let (_, wl_paste) = wayland_tools().ok_or_else(|| "wl-paste is not installed".to_string())?;
    let output = Command::new(wl_paste)
        .arg("--list-types")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|error| format!("could not start wl-paste: {error}"))?;
    if !output.status.success() {
        return Ok(Vec::new());
    }
    Ok(String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect())
}

fn has_type(types: &[String], wanted: &str) -> bool {
    types.iter().any(|mime| mime.eq_ignore_ascii_case(wanted))
}

fn read_wl_type(types: &[String], mime: &str) -> Option<Vec<u8>> {
    if !has_type(types, mime) {
        return None;
    }
    run_wl_paste(Some(mime)).ok().flatten()
}

fn read_wayland(ignore_confidential: bool) -> Result<Option<ClipboardPayload>, String> {
    let types = wl_list_types()?;
    if types.is_empty() {
        return Ok(None);
    }
    if ignore_confidential {
        for hint in [
            "x-kde-passwordManagerHint",
            "application/x-kde-passwordManagerHint",
        ] {
            if let Some(bytes) = read_wl_type(&types, hint) {
                let value = String::from_utf8_lossy(&bytes).to_ascii_lowercase();
                if value.contains("secret") || value.contains("password") {
                    return Ok(None);
                }
            }
        }
    }
    if let Some(bytes) = read_wl_type(&types, "text/uri-list") {
        let text = String::from_utf8_lossy(&bytes);
        let files = uri::parse_uri_list(&text);
        if !files.is_empty() {
            return Ok(Some(ClipboardPayload::Files(files)));
        }
    }
    if let Some(png) = read_wl_type(&types, "image/png") {
        if let Some(payload) = image_payload_from_png(&png) {
            return Ok(Some(payload));
        }
    }
    let text_mimes = [
        "text/plain;charset=utf-8",
        "text/plain",
        "UTF8_STRING",
        "STRING",
        "TEXT",
    ];
    let text_mime = text_mimes
        .iter()
        .copied()
        .find(|mime| has_type(&types, mime));
    if let Some(mime) = text_mime {
        if let Some(bytes) = read_wl_type(&types, mime) {
            if !bytes.is_empty() {
                let text = String::from_utf8_lossy(&bytes).into_owned();
                let html = read_wl_type(&types, "text/html")
                    .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
                    .filter(|html| !html.is_empty());
                let rtf = read_wl_type(&types, "text/rtf")
                    .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
                    .filter(|rtf| !rtf.is_empty());
                return Ok(Some(ClipboardPayload::Text { text, html, rtf }));
            }
        }
    }
    Ok(None)
}

fn image_payload_from_png(png: &[u8]) -> Option<ClipboardPayload> {
    let decoded = image::load_from_memory_with_format(png, image::ImageFormat::Png).ok()?;
    let rgba = decoded.to_rgba8();
    let (width, height) = rgba.dimensions();
    let fingerprint = fingerprint_image(width, height, rgba.as_raw());
    Some(ClipboardPayload::Image {
        png: png.to_vec(),
        width,
        height,
        fingerprint,
    })
}

fn write_wayland(payload: &ClipboardPayload) -> Result<(), String> {
    match payload {
        ClipboardPayload::Text { text, .. } => run_wl_copy(None, text.as_bytes()),
        ClipboardPayload::Image { png, .. } => run_wl_copy(Some("image/png"), png),
        ClipboardPayload::Files(files) => {
            let list = uri::uri_list_from_paths(files);
            run_wl_copy(Some("text/uri-list"), list.as_bytes())
        }
    }
}

// ---------------------------------------------------------------------------
// X11 clipboard reading

struct X11Atoms {
    clipboard: Atom,
    targets: Atom,
    timestamp: Atom,
    utf8_string: Atom,
    text_plain_utf8: Atom,
    text_plain: Atom,
    string: Atom,
    html: Atom,
    rtf: Atom,
    uri_list: Atom,
    png: Atom,
    incr: Atom,
    selection_property: Atom,
    km_hint: Atom,
}

impl X11Atoms {
    fn new(conn: &RustConnection) -> Result<Self, String> {
        let names = [
            "CLIPBOARD",
            "TARGETS",
            "TIMESTAMP",
            "UTF8_STRING",
            "text/plain;charset=utf-8",
            "text/plain",
            "STRING",
            "text/html",
            "text/rtf",
            "text/uri-list",
            "image/png",
            "INCR",
            "_MESTLAUCH_SELECTION",
            "x-kde-passwordManagerHint",
        ];
        let atoms = x11::intern_many(conn, &names)?;
        Ok(Self {
            clipboard: atoms[0],
            targets: atoms[1],
            timestamp: atoms[2],
            utf8_string: atoms[3],
            text_plain_utf8: atoms[4],
            text_plain: atoms[5],
            string: atoms[6],
            html: atoms[7],
            rtf: atoms[8],
            uri_list: atoms[9],
            png: atoms[10],
            incr: atoms[11],
            selection_property: atoms[12],
            km_hint: atoms[13],
        })
    }
}

const X11_LONG_LENGTH: u32 = 4 * 1024 * 1024;

fn create_reader_window(conn: &RustConnection) -> Result<(Window, X11Atoms), String> {
    let root = x11::root(conn);
    let window = conn.generate_id().map_err(|error| error.to_string())?;
    let aux = xproto::CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE);
    conn.create_window(
        0,
        window,
        root,
        0,
        0,
        1,
        1,
        0,
        xproto::WindowClass::COPY_FROM_PARENT,
        0,
        &aux,
    )
    .map_err(|error| error.to_string())?;
    let atoms = X11Atoms::new(conn)?;
    Ok((window, atoms))
}

fn destroy_window(conn: &RustConnection, window: Window) {
    let _ = conn.destroy_window(window);
    let _ = conn.flush();
}

fn request_selection(
    conn: &RustConnection,
    window: Window,
    _owner: Window,
    atoms: &X11Atoms,
    target: Atom,
    timeout: Duration,
) -> Result<Option<Vec<u8>>, String> {
    conn.convert_selection(
        window,
        atoms.clipboard,
        target,
        atoms.selection_property,
        0u32,
    )
    .map_err(|error| error.to_string())?;
    conn.flush().map_err(|error| error.to_string())?;
    let deadline = Instant::now() + timeout;
    loop {
        while let Some(event) = conn.poll_for_event().map_err(|error| error.to_string())? {
            if let x11rb::protocol::Event::SelectionNotify(notify) = event {
                if notify.requestor != window
                    || notify.selection != atoms.clipboard
                    || notify.target != target
                {
                    continue;
                }
                if notify.property == x11rb::NONE as Atom {
                    return Ok(None);
                }
                let reply = conn
                    .get_property(
                        true,
                        window,
                        atoms.selection_property,
                        AtomEnum::ANY,
                        0,
                        X11_LONG_LENGTH,
                    )
                    .map_err(|error| error.to_string())?
                    .reply()
                    .map_err(|error| error.to_string())?;
                if reply.type_ == x11rb::NONE || reply.format == 0 {
                    return Ok(None);
                }
                if reply.type_ == atoms.incr {
                    return read_incr(conn, window, atoms, deadline).map(Some);
                }
                return Ok(Some(reply.value));
            }
        }
        if Instant::now() >= deadline {
            return Ok(None);
        }
        thread::sleep(Duration::from_millis(4));
    }
}

fn read_incr(
    conn: &RustConnection,
    window: Window,
    atoms: &X11Atoms,
    deadline: Instant,
) -> Result<Vec<u8>, String> {
    let mut data = Vec::new();
    let mut deadline = deadline.max(Instant::now() + Duration::from_secs(1));
    loop {
        while let Some(event) = conn.poll_for_event().map_err(|error| error.to_string())? {
            if let x11rb::protocol::Event::PropertyNotify(notify) = event {
                if notify.window != window
                    || notify.atom != atoms.selection_property
                    || notify.state != xproto::Property::NEW_VALUE
                {
                    continue;
                }
                let reply = conn
                    .get_property(
                        true,
                        window,
                        atoms.selection_property,
                        AtomEnum::ANY,
                        0,
                        X11_LONG_LENGTH,
                    )
                    .map_err(|error| error.to_string())?
                    .reply()
                    .map_err(|error| error.to_string())?;
                if reply.format == 0 || reply.value.is_empty() {
                    return Ok(data);
                }
                data.extend_from_slice(&reply.value);
                deadline = Instant::now() + Duration::from_secs(1);
                if data.len() > 64 * 1024 * 1024 {
                    return Ok(data);
                }
            }
        }
        if Instant::now() >= deadline {
            return Err("timed out while reading clipboard data".to_string());
        }
        thread::sleep(Duration::from_millis(4));
    }
}

fn decode_x11_text(target: Atom, atoms: &X11Atoms, bytes: &[u8]) -> String {
    if target == atoms.string {
        bytes.iter().map(|byte| char::from(*byte)).collect()
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    }
}

fn read_x11(ignore_confidential: bool) -> Result<Option<ClipboardPayload>, String> {
    let conn = x11::connect()?;
    let (window, atoms) = create_reader_window(&conn)?;
    let result = (|| {
        let owner = conn
            .get_selection_owner(atoms.clipboard)
            .map_err(|error| error.to_string())?
            .reply()
            .map_err(|error| error.to_string())?
            .owner;
        if owner == x11rb::NONE {
            return Ok(None);
        }
        let supported_targets = request_selection(
            &conn,
            window,
            owner,
            &atoms,
            atoms.targets,
            Duration::from_millis(500),
        )?
        .map(|bytes| {
            bytes
                .chunks_exact(4)
                .map(|chunk| u32::from_ne_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
                .collect::<Vec<Atom>>()
        });
        let supports = |target: Atom| {
            supported_targets
                .as_ref()
                .map(|targets| targets.contains(&target))
                .unwrap_or(true)
        };
        if ignore_confidential && supports(atoms.km_hint) {
            if let Some(bytes) = request_selection(
                &conn,
                window,
                owner,
                &atoms,
                atoms.km_hint,
                Duration::from_millis(400),
            )? {
                let value = String::from_utf8_lossy(&bytes).to_ascii_lowercase();
                if value.contains("secret")
                    || value.contains("password")
                    || value == "1"
                    || value == "true"
                {
                    return Ok(None);
                }
            }
        }
        if supports(atoms.uri_list) {
            if let Some(bytes) = request_selection(
                &conn,
                window,
                owner,
                &atoms,
                atoms.uri_list,
                Duration::from_millis(700),
            )? {
                let text = String::from_utf8_lossy(&bytes);
                let files = uri::parse_uri_list(&text);
                if !files.is_empty() {
                    return Ok(Some(ClipboardPayload::Files(files)));
                }
            }
        }
        if supports(atoms.png) {
            if let Some(png) = request_selection(
                &conn,
                window,
                owner,
                &atoms,
                atoms.png,
                Duration::from_millis(700),
            )? {
                if let Some(payload) = image_payload_from_png(&png) {
                    return Ok(Some(payload));
                }
            }
        }
        for target in [
            atoms.utf8_string,
            atoms.text_plain_utf8,
            atoms.text_plain,
            atoms.string,
        ] {
            if !supports(target) {
                continue;
            }
            if let Some(bytes) = request_selection(
                &conn,
                window,
                owner,
                &atoms,
                target,
                Duration::from_millis(700),
            )? {
                if bytes.is_empty() {
                    continue;
                }
                let text = decode_x11_text(target, &atoms, &bytes);
                if text.is_empty() {
                    continue;
                }
                let html = if supports(atoms.html) {
                    request_selection(
                        &conn,
                        window,
                        owner,
                        &atoms,
                        atoms.html,
                        Duration::from_millis(400),
                    )?
                    .map(|bytes| decode_x11_text(atoms.html, &atoms, &bytes))
                    .filter(|html| !html.is_empty())
                } else {
                    None
                };
                let rtf = if supports(atoms.rtf) {
                    request_selection(
                        &conn,
                        window,
                        owner,
                        &atoms,
                        atoms.rtf,
                        Duration::from_millis(400),
                    )?
                    .map(|bytes| decode_x11_text(atoms.rtf, &atoms, &bytes))
                    .filter(|rtf| !rtf.is_empty())
                } else {
                    None
                };
                return Ok(Some(ClipboardPayload::Text { text, html, rtf }));
            }
        }
        Ok(None)
    })();
    destroy_window(&conn, window);
    result
}

// ---------------------------------------------------------------------------
// X11 clipboard writing (selection owner)

struct PreparedClipboard {
    text: Option<String>,
    html: Option<String>,
    rtf: Option<String>,
    files: Vec<String>,
    png: Option<Vec<u8>>,
}

impl PreparedClipboard {
    fn new(payload: &ClipboardPayload) -> Self {
        match payload {
            ClipboardPayload::Text { text, html, rtf } => Self {
                text: Some(text.clone()),
                html: html.clone(),
                rtf: rtf.clone(),
                files: Vec::new(),
                png: None,
            },
            ClipboardPayload::Image { png, .. } => Self {
                text: None,
                html: None,
                rtf: None,
                files: Vec::new(),
                png: Some(png.clone()),
            },
            ClipboardPayload::Files(files) => Self {
                text: None,
                html: None,
                rtf: None,
                files: files.clone(),
                png: None,
            },
        }
    }

    fn targets(&self, atoms: &X11Atoms) -> Vec<Atom> {
        let mut targets = vec![atoms.targets, atoms.timestamp];
        if let Some(text) = &self.text {
            if !text.is_empty() {
                targets.extend_from_slice(&[
                    atoms.utf8_string,
                    atoms.text_plain_utf8,
                    atoms.text_plain,
                    atoms.string,
                ]);
            }
            if self.html.is_some() {
                targets.push(atoms.html);
            }
            if self.rtf.is_some() {
                targets.push(atoms.rtf);
            }
        }
        if self.png.is_some() {
            targets.push(atoms.png);
        }
        if !self.files.is_empty() {
            targets.push(atoms.uri_list);
        }
        targets
    }

    fn data_for(&self, atoms: &X11Atoms, target: Atom) -> Option<(Atom, Vec<u8>)> {
        if let Some(text) = &self.text {
            if target == atoms.utf8_string
                || target == atoms.text_plain_utf8
                || target == atoms.text_plain
            {
                return Some((target, text.as_bytes().to_vec()));
            }
            if target == atoms.string {
                let mut bytes = Vec::with_capacity(text.len());
                for ch in text.chars() {
                    if ch as u32 <= 0xFF {
                        bytes.push(ch as u8);
                    } else {
                        bytes.push(b'?');
                    }
                }
                return Some((atoms.string, bytes));
            }
            if target == atoms.html {
                if let Some(html) = &self.html {
                    return Some((atoms.html, html.as_bytes().to_vec()));
                }
            }
            if target == atoms.rtf {
                if let Some(rtf) = &self.rtf {
                    return Some((atoms.rtf, rtf.as_bytes().to_vec()));
                }
            }
        }
        if target == atoms.png {
            if let Some(png) = &self.png {
                return Some((atoms.png, png.clone()));
            }
        }
        if target == atoms.uri_list && !self.files.is_empty() {
            return Some((
                atoms.uri_list,
                uri::uri_list_from_paths(&self.files).into_bytes(),
            ));
        }
        None
    }
}

struct X11ServerHandle {
    tx: mpsc::Sender<WriteRequest>,
}

struct WriteRequest {
    payload: ClipboardPayload,
    reply: mpsc::Sender<Result<(), String>>,
}

fn x11_server_handle() -> &'static Mutex<Option<X11ServerHandle>> {
    static SERVER: OnceLock<Mutex<Option<X11ServerHandle>>> = OnceLock::new();
    SERVER.get_or_init(|| Mutex::new(None))
}

fn write_x11(payload: &ClipboardPayload) -> Result<(), String> {
    let mut guard = x11_server_handle()
        .lock()
        .map_err(|_| "clipboard server lock poisoned".to_string())?;
    if guard.is_none() {
        let (tx, rx) = mpsc::channel::<WriteRequest>();
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();
        thread::spawn(move || x11_server_loop(rx, ready_tx));
        match ready_rx.recv() {
            Ok(Ok(())) => *guard = Some(X11ServerHandle { tx }),
            Ok(Err(error)) => return Err(error),
            Err(_) => return Err("clipboard server stopped before starting".to_string()),
        }
    }
    let handle = guard.as_ref().expect("clipboard server initialized");
    let (reply_tx, reply_rx) = mpsc::channel();
    handle
        .tx
        .send(WriteRequest {
            payload: payload.clone(),
            reply: reply_tx,
        })
        .map_err(|_| "clipboard server is not running".to_string())?;
    match reply_rx.recv() {
        Ok(result) => result,
        Err(_) => Err("clipboard server stopped".to_string()),
    }
}

struct IncrTransfer {
    requestor: Window,
    property: Atom,
    data_type: Atom,
    data: Vec<u8>,
    offset: usize,
}

fn x11_server_loop(rx: mpsc::Receiver<WriteRequest>, ready: mpsc::Sender<Result<(), String>>) {
    let conn = match x11::connect() {
        Ok(conn) => conn,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    let result = (|| -> Result<(u32, X11Atoms), String> {
        let root = x11::root(&conn);
        let window = conn.generate_id().map_err(|error| error.to_string())?;
        let aux = xproto::CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE);
        conn.create_window(
            0,
            window,
            root,
            0,
            0,
            1,
            1,
            0,
            xproto::WindowClass::COPY_FROM_PARENT,
            0,
            &aux,
        )
        .map_err(|error| error.to_string())?;
        conn.flush().map_err(|error| error.to_string())?;
        let atoms = X11Atoms::new(&conn)?;
        Ok((window, atoms))
    })();
    let (window, atoms) = match result {
        Ok(value) => {
            let _ = ready.send(Ok(()));
            value
        }
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };

    let mut owned = false;
    let mut prepared: Option<PreparedClipboard> = None;
    let mut pending_incr: Vec<IncrTransfer> = Vec::new();

    loop {
        while let Ok(request) = rx.try_recv() {
            let data = PreparedClipboard::new(&request.payload);
            match conn.set_selection_owner(window, atoms.clipboard, 0u32) {
                Ok(cookie) => match cookie.check() {
                    Ok(()) => {
                        let _ = conn.flush();
                        owned = true;
                        prepared = Some(data);
                        let _ = request.reply.send(Ok(()));
                    }
                    Err(error) => {
                        let _ = request.reply.send(Err(error.to_string()));
                    }
                },
                Err(error) => {
                    let _ = request.reply.send(Err(error.to_string()));
                }
            }
        }
        let mut worked = false;
        loop {
            match conn.poll_for_event() {
                Ok(Some(event)) => {
                    worked = true;
                    match event {
                        x11rb::protocol::Event::SelectionRequest(request) => {
                            handle_selection_request(
                                &conn,
                                &atoms,
                                window,
                                owned,
                                prepared.as_ref(),
                                &request,
                                &mut pending_incr,
                            );
                        }
                        x11rb::protocol::Event::SelectionClear(clear) => {
                            if clear.selection == atoms.clipboard {
                                owned = false;
                            }
                        }
                        x11rb::protocol::Event::PropertyNotify(notify) => {
                            if notify.state == xproto::Property::DELETE {
                                serve_incr_chunk(&conn, &atoms, &notify, &mut pending_incr);
                            }
                        }
                        _ => {}
                    }
                }
                Ok(None) | Err(_) => break,
            }
        }
        if !worked {
            thread::sleep(Duration::from_millis(20));
        }
    }
}

fn handle_selection_request(
    conn: &RustConnection,
    atoms: &X11Atoms,
    owner_window: Window,
    owned: bool,
    prepared: Option<&PreparedClipboard>,
    request: &xproto::SelectionRequestEvent,
    pending_incr: &mut Vec<IncrTransfer>,
) {
    let property = if request.property == x11rb::NONE as Atom {
        request.target
    } else {
        request.property
    };
    let mut answered = false;
    if owned && request.selection == atoms.clipboard {
        if let Some(prepared) = prepared {
            if request.target == atoms.targets {
                let targets = prepared.targets(atoms);
                let _ = conn
                    .change_property32(
                        xproto::PropMode::REPLACE,
                        request.requestor,
                        property,
                        AtomEnum::ATOM,
                        &targets,
                    )
                    .map(|cookie| cookie.check());
                answered = true;
            } else if request.target == atoms.timestamp {
                let _ = conn
                    .change_property32(
                        xproto::PropMode::REPLACE,
                        request.requestor,
                        property,
                        AtomEnum::INTEGER,
                        &[0],
                    )
                    .map(|cookie| cookie.check());
                answered = true;
            } else if let Some((data_type, data)) = prepared.data_for(atoms, request.target) {
                if data.len() > 256 * 1024 {
                    let _ = conn.change_window_attributes(
                        request.requestor,
                        &xproto::ChangeWindowAttributesAux::new()
                            .event_mask(EventMask::PROPERTY_CHANGE),
                    );
                    let len = data.len() as u32;
                    let _ = conn
                        .change_property32(
                            xproto::PropMode::REPLACE,
                            request.requestor,
                            property,
                            atoms.incr,
                            &[len],
                        )
                        .map(|cookie| cookie.check());
                    pending_incr.push(IncrTransfer {
                        requestor: request.requestor,
                        property,
                        data_type,
                        data,
                        offset: 0,
                    });
                    answered = true;
                    let _ = conn.flush();
                } else {
                    let _ = conn
                        .change_property8(
                            xproto::PropMode::REPLACE,
                            request.requestor,
                            property,
                            data_type,
                            &data,
                        )
                        .map(|cookie| cookie.check());
                    answered = true;
                }
            }
        }
    }
    let notify = xproto::SelectionNotifyEvent {
        response_type: xproto::SELECTION_NOTIFY_EVENT,
        sequence: 0,
        time: request.time,
        requestor: request.requestor,
        selection: request.selection,
        target: request.target,
        property: if answered {
            property
        } else {
            x11rb::NONE as Atom
        },
    };
    let _ = conn
        .send_event(false, request.requestor, EventMask::NO_EVENT, &notify)
        .map(|cookie| cookie.check());
    let _ = owner_window;
    let _ = conn.flush();
}

fn serve_incr_chunk(
    conn: &RustConnection,
    _atoms: &X11Atoms,
    notify: &xproto::PropertyNotifyEvent,
    pending_incr: &mut Vec<IncrTransfer>,
) {
    let Some(index) = pending_incr.iter().position(|transfer| {
        transfer.requestor == notify.window && transfer.property == notify.atom
    }) else {
        return;
    };
    if pending_incr[index].offset >= pending_incr[index].data.len() {
        let transfer = pending_incr.remove(index);
        let _ = conn
            .change_property8(
                xproto::PropMode::REPLACE,
                notify.window,
                transfer.property,
                transfer.data_type,
                &[],
            )
            .map(|cookie| cookie.check());
        let _ = conn.flush();
        return;
    }
    let chunk_size = 64 * 1024;
    let (property, data_type, chunk) = {
        let transfer = &mut pending_incr[index];
        let end = (transfer.offset + chunk_size).min(transfer.data.len());
        let chunk = transfer.data[transfer.offset..end].to_vec();
        transfer.offset = end;
        (transfer.property, transfer.data_type, chunk)
    };
    let _ = conn
        .change_property8(
            xproto::PropMode::REPLACE,
            notify.window,
            property,
            data_type,
            &chunk,
        )
        .map(|cookie| cookie.check());
    let _ = conn.flush();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::clipboard::fingerprint_text;

    #[test]
    fn fingerprints_distinguish_text_payloads() {
        let plain = ClipboardPayload::Text {
            text: "hello".into(),
            html: None,
            rtf: None,
        };
        let rich = ClipboardPayload::Text {
            text: "hello".into(),
            html: Some("<b>hello</b>".into()),
            rtf: None,
        };
        assert_ne!(payload_fingerprint(&plain), payload_fingerprint(&rich));
        assert_eq!(payload_fingerprint(&plain), fingerprint_text("hello"));
    }

    #[test]
    fn image_payload_roundtrips_png_dimensions() {
        let image = image::RgbaImage::from_pixel(2, 3, image::Rgba([10, 20, 30, 255]));
        let mut png = Vec::new();
        image::DynamicImage::ImageRgba8(image)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let ClipboardPayload::Image { width, height, .. } =
            image_payload_from_png(&png).expect("png decodes")
        else {
            panic!("expected image payload");
        };
        assert_eq!((width, height), (2, 3));
    }

    #[test]
    fn wl_copy_does_not_wait_for_daemon_stderr() {
        use std::os::unix::fs::PermissionsExt;
        use std::time::{Duration, Instant};

        static NEXT_SCRIPT: AtomicU64 = AtomicU64::new(0);
        let id = NEXT_SCRIPT.fetch_add(1, Ordering::Relaxed);
        let script = std::env::temp_dir().join(format!(
            "mestlauch-fake-wl-copy-{}-{id}.sh",
            std::process::id()
        ));
        std::fs::write(
            &script,
            "#!/bin/sh\ncat >/dev/null\necho 'simulated wl-copy failure' >&2\nsleep 5 &\nexit 1\n",
        )
        .expect("write fake wl-copy");
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755))
            .expect("chmod fake wl-copy");

        let started = Instant::now();
        let result = run_wl_copy_program(&script, None, b"hello");
        let elapsed = started.elapsed();
        let _ = std::fs::remove_file(&script);

        assert!(elapsed < Duration::from_secs(2), "wl-copy waited {elapsed:?}");
        let error = result.expect_err("fake wl-copy should fail");
        assert!(error.contains("simulated wl-copy failure"), "{error}");
    }
}
