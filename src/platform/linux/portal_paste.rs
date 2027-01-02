//! XDG Desktop Portal RemoteDesktop fallback for automatic paste.
//!
//! Compositors without `zwp_virtual_keyboard_manager_v1` (notably KDE Plasma
//! Wayland) reject `wtype`. The RemoteDesktop portal can inject an evdev
//! Ctrl+V chord after one user consent. A restore token saved from `Start`
//! lets later runs reuse that permission; the portal session itself is kept
//! alive for the lifetime of the process so each paste avoids a fresh prompt.

use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use futures_lite::StreamExt;
use futures_lite::future::race;
use zbus::zvariant::{DynamicType, OwnedObjectPath, OwnedValue, Value};
use zbus::{Connection, MatchRule, MessageStream};

const PORTAL_SERVICE: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const REMOTE_DESKTOP_INTERFACE: &str = "org.freedesktop.portal.RemoteDesktop";
const REQUEST_INTERFACE: &str = "org.freedesktop.portal.Request";
const SESSION_INTERFACE: &str = "org.freedesktop.portal.Session";

const DEVICE_KEYBOARD: u32 = 1;
const PERSIST_MODE_PERSISTENT: u32 = 2;

const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);
const START_TIMEOUT: Duration = Duration::from_secs(120);
const CLOSE_TIMEOUT: Duration = Duration::from_secs(2);
const CHORD_HOLD: Duration = Duration::from_millis(10);

// Linux evdev keycodes (linux/input-event-codes.h).
const KEY_LEFTCTRL: i32 = 29;
const KEY_V: i32 = 47;

type Options = HashMap<&'static str, Value<'static>>;

struct PortalSession {
    connection: Connection,
    session_handle: OwnedObjectPath,
}

struct NewSession {
    connection: Connection,
    session_handle: OwnedObjectPath,
    restore_token: Option<String>,
}

struct StartedSession {
    session_handle: OwnedObjectPath,
    restore_token: Option<String>,
}

enum ResponseError {
    Timeout,
    Failed(String),
}

static SESSION: Mutex<Option<PortalSession>> = Mutex::new(None);
static NEXT_TOKEN: AtomicU64 = AtomicU64::new(0);

pub fn paste_ctrl_v() -> Result<(), String> {
    let mut guard = SESSION
        .lock()
        .map_err(|_| "desktop portal session lock poisoned".to_string())?;

    let mut previous_error = None;
    if let Some(session) = guard.as_ref() {
        eprintln!("mestlauch[paste/portal]: trying cached session");
        match async_io::block_on(notify_ctrl_v(&session.connection, &session.session_handle)) {
            Ok(()) => {
                eprintln!("mestlauch[paste/portal]: cached session injected Ctrl+V");
                return Ok(());
            }
            Err(error) => {
                eprintln!("mestlauch[paste/portal]: cached session failed: {error}");
                previous_error = Some(error);
                if let Some(old) = guard.take() {
                    async_io::block_on(close_portal_object(
                        &old.connection,
                        old.session_handle.as_str(),
                        SESSION_INTERFACE,
                    ));
                }
            }
        }
    }

    let token_path = token_path();
    let stored_token = load_restore_token(&token_path);
    eprintln!(
        "mestlauch[paste/portal]: stored restore token present={}",
        stored_token.is_some()
    );
    let started = match async_io::block_on(establish_session(stored_token.as_deref())) {
        Ok(started) => started,
        Err(error) => {
            eprintln!("mestlauch[paste/portal]: session establishment failed: {error}");
            let _ = save_restore_token(&token_path, None);
            return Err(join_errors(previous_error, error));
        }
    };
    eprintln!(
        "mestlauch[paste/portal]: new session started, restore token present={}",
        started.restore_token.is_some()
    );
    if let Err(error) = save_restore_token(&token_path, started.restore_token.as_deref()) {
        eprintln!("mestlauch: could not store portal restore token: {error}");
    }
    if let Err(error) =
        async_io::block_on(notify_ctrl_v(&started.connection, &started.session_handle))
    {
        eprintln!("mestlauch[paste/portal]: new session injection failed: {error}");
        async_io::block_on(close_portal_object(
            &started.connection,
            started.session_handle.as_str(),
            SESSION_INTERFACE,
        ));
        let _ = save_restore_token(&token_path, None);
        return Err(join_errors(previous_error, error));
    }
    eprintln!("mestlauch[paste/portal]: new session injected Ctrl+V");
    *guard = Some(PortalSession {
        connection: started.connection,
        session_handle: started.session_handle,
    });
    Ok(())
}

fn join_errors(previous: Option<String>, current: String) -> String {
    match previous {
        Some(previous) => format!("{previous}; {current}"),
        None => current,
    }
}

fn next_token() -> String {
    let id = NEXT_TOKEN.fetch_add(1, Ordering::Relaxed);
    format!("mestlauch_{}_{}", std::process::id(), id)
}

async fn establish_session(stored_token: Option<&str>) -> Result<NewSession, String> {
    let connection = Connection::session()
        .await
        .map_err(|error| format!("could not connect to the session bus: {error}"))?;
    let sender = connection
        .unique_name()
        .map(|name| name.as_str().to_string())
        .ok_or_else(|| "session bus connection has no unique name".to_string())?;
    eprintln!(
        "mestlauch[paste/portal]: session bus connected as {} with restore token={}",
        sender,
        stored_token.is_some()
    );

    let mut token = stored_token.map(str::to_string);
    let started = loop {
        match begin_session(&connection, &sender, token.as_deref()).await {
            Ok(started) => break started,
            Err((retry_without_token, error)) => {
                eprintln!("mestlauch[paste/portal]: portal session attempt failed: {error}");
                if retry_without_token && token.is_some() {
                    eprintln!(
                        "mestlauch[paste/portal]: retrying session without stored restore token"
                    );
                    token = None;
                    continue;
                }
                return Err(error);
            }
        }
    };
    Ok(NewSession {
        connection,
        session_handle: started.session_handle,
        restore_token: started.restore_token,
    })
}

async fn begin_session(
    connection: &Connection,
    sender: &str,
    restore_token: Option<&str>,
) -> Result<StartedSession, (bool, String)> {
    let handle_token = next_token();
    let mut create_options = Options::new();
    create_options.insert("handle_token", Value::new(handle_token.clone()));
    create_options.insert("session_handle_token", Value::new(next_token()));
    let create_results = call_request(
        connection,
        sender,
        &handle_token,
        REQUEST_TIMEOUT,
        "CreateSession",
        &create_options,
    )
    .await
    .map_err(|error| (false, error))?;
    let session_handle =
        session_handle_from_results(&create_results).map_err(|error| (false, error))?;
    eprintln!(
        "mestlauch[paste/portal]: CreateSession ok handle={}",
        session_handle.as_str()
    );

    let handle_token = next_token();
    let mut select_options = Options::new();
    select_options.insert("handle_token", Value::new(handle_token.clone()));
    select_options.insert("types", Value::new(DEVICE_KEYBOARD));
    select_options.insert("persist_mode", Value::new(PERSIST_MODE_PERSISTENT));
    if let Some(token) = restore_token {
        select_options.insert("restore_token", Value::new(token.to_string()));
    }
    let select_body = (session_handle.clone(), &select_options);
    if let Err(error) = call_request(
        connection,
        sender,
        &handle_token,
        REQUEST_TIMEOUT,
        "SelectDevices",
        &select_body,
    )
    .await
    {
        eprintln!("mestlauch[paste/portal]: SelectDevices failed: {error}");
        close_session(connection, &session_handle).await;
        return Err((restore_token.is_some(), error));
    }
    eprintln!(
        "mestlauch[paste/portal]: SelectDevices ok restore_token={}",
        restore_token.is_some()
    );

    let handle_token = next_token();
    let mut start_options = Options::new();
    start_options.insert("handle_token", Value::new(handle_token.clone()));
    let start_body = (session_handle.clone(), "", &start_options);
    let start_results = match call_request(
        connection,
        sender,
        &handle_token,
        START_TIMEOUT,
        "Start",
        &start_body,
    )
    .await
    {
        Ok(results) => results,
        Err(error) => {
            close_session(connection, &session_handle).await;
            return Err((false, error));
        }
    };
    let devices = devices_from_results(&start_results);
    let restore_token = restore_token_from_results(&start_results);
    eprintln!(
        "mestlauch[paste/portal]: Start ok devices=0x{devices:x} restore_token={}",
        restore_token.is_some()
    );
    if devices & DEVICE_KEYBOARD == 0 {
        close_session(connection, &session_handle).await;
        return Err((
            false,
            "desktop portal did not grant keyboard access".to_string(),
        ));
    }
    Ok(StartedSession {
        session_handle,
        restore_token,
    })
}

async fn call_request<B>(
    connection: &Connection,
    sender: &str,
    token: &str,
    timeout: Duration,
    method: &str,
    body: &B,
) -> Result<HashMap<String, OwnedValue>, String>
where
    B: serde::Serialize + DynamicType,
{
    let expected = request_path_for(sender, token);
    let mut stream = response_stream(connection, &expected).await?;
    let reply = connection
        .call_method(
            Some(PORTAL_SERVICE),
            PORTAL_PATH,
            Some(REMOTE_DESKTOP_INTERFACE),
            method,
            body,
        )
        .await
        .map_err(|error| format!("{method} failed: {error}"))?;
    let handle: OwnedObjectPath = reply
        .body()
        .deserialize()
        .map_err(|error| format!("{method} returned an invalid handle: {error}"))?;
    if handle.as_str() != expected {
        stream = response_stream(connection, handle.as_str()).await?;
    }
    match wait_for_response(stream, timeout).await {
        Ok(results) => Ok(results),
        Err(ResponseError::Timeout) => {
            close_portal_object(connection, handle.as_str(), REQUEST_INTERFACE).await;
            Err(format!("{method} timed out waiting for the desktop portal"))
        }
        Err(ResponseError::Failed(error)) => Err(format!("{method} failed: {error}")),
    }
}

async fn response_stream(connection: &Connection, path: &str) -> Result<MessageStream, String> {
    let rule = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface(REQUEST_INTERFACE)
        .map_err(|error| format!("invalid portal request interface: {error}"))?
        .member("Response")
        .map_err(|error| format!("invalid portal signal member: {error}"))?
        .path(path.to_string())
        .map_err(|error| format!("invalid portal request path: {error}"))?
        .build();
    MessageStream::for_match_rule(rule, connection, None)
        .await
        .map_err(|error| format!("could not subscribe to portal responses: {error}"))
}

async fn wait_for_response(
    mut stream: MessageStream,
    timeout: Duration,
) -> Result<HashMap<String, OwnedValue>, ResponseError> {
    let response = async {
        while let Some(message) = stream.next().await {
            let message = match message {
                Ok(message) => message,
                Err(error) => {
                    return Err(ResponseError::Failed(format!(
                        "portal signal stream failed: {error}"
                    )));
                }
            };
            let parsed = message
                .body()
                .deserialize::<(u32, HashMap<String, OwnedValue>)>();
            return match parsed {
                Ok((0, results)) => Ok(results),
                Ok((1, _)) => Err(ResponseError::Failed("request was cancelled".to_string())),
                Ok((_, _)) => Err(ResponseError::Failed(
                    "desktop portal rejected the request".to_string(),
                )),
                Err(error) => Err(ResponseError::Failed(format!(
                    "invalid response from portal: {error}"
                ))),
            };
        }
        Err(ResponseError::Failed(
            "desktop portal closed the request without responding".to_string(),
        ))
    };
    let timer = async {
        async_io::Timer::after(timeout).await;
        Err(ResponseError::Timeout)
    };
    race(response, timer).await
}

async fn notify_ctrl_v(
    connection: &Connection,
    session_handle: &OwnedObjectPath,
) -> Result<(), String> {
    let options = Options::new();
    if let Err(error) = notify_keycode(connection, session_handle, KEY_LEFTCTRL, 1, &options).await
    {
        let _ = notify_keycode(connection, session_handle, KEY_LEFTCTRL, 0, &options).await;
        return Err(error);
    }
    let mut error = notify_keycode(connection, session_handle, KEY_V, 1, &options)
        .await
        .err();
    async_io::Timer::after(CHORD_HOLD).await;
    if let Err(release_error) = notify_keycode(connection, session_handle, KEY_V, 0, &options).await
    {
        if error.is_none() {
            error = Some(release_error);
        }
    }
    if let Err(release_error) =
        notify_keycode(connection, session_handle, KEY_LEFTCTRL, 0, &options).await
    {
        if error.is_none() {
            error = Some(release_error);
        }
    }
    match error {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

async fn notify_keycode(
    connection: &Connection,
    session_handle: &OwnedObjectPath,
    keycode: i32,
    state: u32,
    options: &Options,
) -> Result<(), String> {
    let body = (session_handle.clone(), options, keycode, state);
    connection
        .call_method(
            Some(PORTAL_SERVICE),
            PORTAL_PATH,
            Some(REMOTE_DESKTOP_INTERFACE),
            "NotifyKeyboardKeycode",
            &body,
        )
        .await
        .map_err(|error| format!("NotifyKeyboardKeycode failed: {error}"))?;
    Ok(())
}

async fn close_session(connection: &Connection, session_handle: &OwnedObjectPath) {
    close_portal_object(connection, session_handle.as_str(), SESSION_INTERFACE).await;
}

async fn close_portal_object(connection: &Connection, path: &str, interface: &str) {
    let close = async {
        let _ = connection
            .call_method(Some(PORTAL_SERVICE), path, Some(interface), "Close", &())
            .await;
    };
    let timer = async {
        async_io::Timer::after(CLOSE_TIMEOUT).await;
    };
    race(close, timer).await;
}

fn request_path_for(sender: &str, token: &str) -> String {
    let sender = sender.strip_prefix(':').unwrap_or(sender).replace('.', "_");
    format!("{PORTAL_PATH}/request/{sender}/{token}")
}

fn session_handle_from_results(
    results: &HashMap<String, OwnedValue>,
) -> Result<OwnedObjectPath, String> {
    let value = results
        .get("session_handle")
        .ok_or_else(|| "portal did not return a session handle".to_string())?;
    if let Ok(path) = OwnedObjectPath::try_from(value.try_clone().map_err(|e| e.to_string())?) {
        return Ok(path);
    }
    if let Ok(text) = String::try_from(value.try_clone().map_err(|e| e.to_string())?) {
        return OwnedObjectPath::try_from(text)
            .map_err(|error| format!("portal returned an invalid session handle: {error}"));
    }
    Err("portal returned a session handle of an unsupported type".to_string())
}

fn devices_from_results(results: &HashMap<String, OwnedValue>) -> u32 {
    results
        .get("devices")
        .and_then(|value| value.try_clone().ok())
        .and_then(|value| u32::try_from(value).ok())
        .unwrap_or(0)
}

fn restore_token_from_results(results: &HashMap<String, OwnedValue>) -> Option<String> {
    let value = results.get("restore_token")?.try_clone().ok()?;
    let token = String::try_from(value).ok()?;
    clean_token(&token)
}

fn clean_token(raw: &str) -> Option<String> {
    let token = raw.trim();
    if token.is_empty()
        || token
            .chars()
            .any(|ch| ch.is_whitespace() || ch.is_control())
    {
        None
    } else {
        Some(token.to_string())
    }
}

fn token_path() -> PathBuf {
    let dir = crate::runtime::data_dir()
        .cloned()
        .unwrap_or_else(crate::runtime::default_profile_dir);
    dir.join("portal_remote_desktop.token")
}

fn load_restore_token(path: &Path) -> Option<String> {
    let contents = fs::read_to_string(path).ok()?;
    clean_token(&contents)
}

fn save_restore_token(path: &Path, token: Option<&str>) -> Result<(), String> {
    let Some(token) = token.and_then(clean_token) else {
        return match fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(format!(
                "could not remove portal restore token {}: {error}",
                path.display()
            )),
        };
    };
    let parent = path.parent().ok_or_else(|| {
        format!(
            "portal restore token path has no parent: {}",
            path.display()
        )
    })?;
    fs::create_dir_all(parent).map_err(|error| {
        format!(
            "could not create portal restore token directory {}: {error}",
            parent.display()
        )
    })?;
    static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);
    let temp = parent.join(format!(
        ".{}.{}.{}.tmp",
        path.file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("portal_remote_desktop.token"),
        std::process::id(),
        NEXT_TEMP.fetch_add(1, Ordering::Relaxed)
    ));
    let write_result = (|| -> Result<(), std::io::Error> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temp)?;
        file.write_all(token.as_bytes())?;
        file.write_all(b"\n")?;
        file.sync_all()
    })();
    if let Err(error) = write_result {
        let _ = fs::remove_file(&temp);
        return Err(format!(
            "could not write portal restore token {}: {error}",
            temp.display()
        ));
    }
    if let Err(error) = fs::rename(&temp, path) {
        let _ = fs::remove_file(&temp);
        return Err(format!(
            "could not save portal restore token {}: {error}",
            path.display()
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    static NEXT_TEST_DIR: AtomicU64 = AtomicU64::new(0);

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "mestlaunch-portal-paste-{}-{}-{name}",
            std::process::id(),
            NEXT_TEST_DIR.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn owned_value(value: impl Into<Value<'static>>) -> OwnedValue {
        OwnedValue::try_from(value.into()).unwrap()
    }

    #[test]
    fn request_path_matches_portal_sender_sanitization() {
        assert_eq!(
            request_path_for(":1.42", "mestlauch_7"),
            "/org/freedesktop/portal/desktop/request/1_42/mestlauch_7"
        );
        assert_eq!(
            request_path_for(":1.42", "token"),
            request_path_for("1.42", "token")
        );
    }

    #[test]
    fn refresh_tokens_are_unique_object_path_elements() {
        let first = next_token();
        let second = next_token();
        assert_ne!(first, second);
        for token in [first, second] {
            assert!(!token.is_empty());
            assert!(
                token
                    .chars()
                    .all(|ch| ch.is_ascii_alphanumeric() || ch == '_'),
                "{token}"
            );
        }
    }

    #[test]
    fn session_handle_accepts_strings_and_object_paths() {
        let mut string_results = HashMap::new();
        string_results.insert(
            "session_handle".to_string(),
            owned_value("/org/freedesktop/portal/desktop/session/1_42/mestlauch_1".to_string()),
        );
        let handle = session_handle_from_results(&string_results).unwrap();
        assert_eq!(
            handle.as_str(),
            "/org/freedesktop/portal/desktop/session/1_42/mestlauch_1"
        );

        let path =
            OwnedObjectPath::try_from("/org/freedesktop/portal/desktop/session/1_42/mestlauch_2")
                .unwrap();
        let mut path_results = HashMap::new();
        path_results.insert("session_handle".to_string(), owned_value(path));
        let handle = session_handle_from_results(&path_results).unwrap();
        assert_eq!(
            handle.as_str(),
            "/org/freedesktop/portal/desktop/session/1_42/mestlauch_2"
        );
    }

    #[test]
    fn session_handle_rejects_missing_or_invalid_values() {
        assert!(session_handle_from_results(&HashMap::new()).is_err());
        let mut results = HashMap::new();
        results.insert("session_handle".to_string(), owned_value("not/a/path"));
        assert!(session_handle_from_results(&results).is_err());
    }

    #[test]
    fn start_results_report_devices_and_restore_token() {
        let mut results = HashMap::new();
        results.insert("devices".to_string(), owned_value(DEVICE_KEYBOARD));
        results.insert(
            "restore_token".to_string(),
            owned_value("fresh-token".to_string()),
        );
        assert_eq!(devices_from_results(&results), DEVICE_KEYBOARD);
        assert_eq!(
            restore_token_from_results(&results).as_deref(),
            Some("fresh-token")
        );

        let empty = HashMap::new();
        assert_eq!(devices_from_results(&empty), 0);
        assert_eq!(restore_token_from_results(&empty), None);
    }

    #[test]
    fn token_store_round_trips_with_private_permissions_and_clears() {
        let dir = temp_dir("token");
        let path = dir.join("portal_remote_desktop.token");
        assert_eq!(load_restore_token(&path), None);
        save_restore_token(&path, Some("secret-token")).unwrap();
        let contents = fs::read_to_string(&path).unwrap();
        assert_eq!(contents, "secret-token\n");
        assert_eq!(load_restore_token(&path).as_deref(), Some("secret-token"));
        let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);

        save_restore_token(&path, Some("second-token")).unwrap();
        assert_eq!(load_restore_token(&path).as_deref(), Some("second-token"));

        save_restore_token(&path, None).unwrap();
        assert!(!path.exists());
        save_restore_token(&path, None).unwrap();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn token_parser_rejects_blank_and_embedded_whitespace_tokens() {
        assert_eq!(clean_token("  abc123 \n"), Some("abc123".to_string()));
        assert_eq!(clean_token(""), None);
        assert_eq!(clean_token(" \n"), None);
        assert_eq!(clean_token("abc def"), None);
        assert_eq!(clean_token("abc\ndef"), None);
    }
}
