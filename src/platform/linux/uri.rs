use std::ffi::OsString;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

pub(crate) fn path_to_file_uri(path: &Path) -> String {
    let mut uri = String::from("file://");
    let bytes = path.as_os_str().as_bytes();
    if !bytes.starts_with(b"/") {
        // Relative paths are resolved so the resulting URI is absolute.
        let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
        return path_to_file_uri(&absolute);
    }
    for &byte in bytes {
        if is_unreserved(byte) || byte == b'/' {
            uri.push(byte as char);
        } else {
            uri.push('%');
            uri.push(hex_digit(byte >> 4));
            uri.push(hex_digit(byte & 0x0f));
        }
    }
    uri
}

fn is_unreserved(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~')
}

fn hex_digit(value: u8) -> char {
    match value {
        0..=9 => (b'0' + value) as char,
        10..=15 => (b'A' + (value - 10)) as char,
        _ => '0',
    }
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

pub(crate) fn file_uri_to_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let path_start = if rest.starts_with('/') {
        0
    } else if let Some(after) = rest.strip_prefix("localhost/") {
        // Reinsert the leading slash consumed by the host separator.
        return percent_decode(after).map(|mut bytes| {
            bytes.insert(0, b'/');
            PathBuf::from(OsString::from_vec(bytes))
        });
    } else {
        return None;
    };
    percent_decode(&rest[path_start..]).map(|bytes| PathBuf::from(OsString::from_vec(bytes)))
}

fn percent_decode(input: &str) -> Option<Vec<u8>> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            if index + 2 >= bytes.len() {
                return None;
            }
            let high = hex_value(bytes[index + 1])?;
            let low = hex_value(bytes[index + 2])?;
            out.push((high << 4) | low);
            index += 3;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    Some(out)
}

/// Parses the `text/uri-list` clipboard format into local filesystem paths.
pub(crate) fn parse_uri_list(text: &str) -> Vec<String> {
    let mut files = Vec::new();
    for line in text.lines() {
        let line = line.trim_end_matches('\r').trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(path) = file_uri_to_path(line) {
            let text = path.to_string_lossy().to_string();
            if !files.contains(&text) {
                files.push(text);
            }
        }
    }
    files
}

pub(crate) fn uri_list_from_paths(files: &[String]) -> String {
    let mut out = String::new();
    for file in files {
        out.push_str(&path_to_file_uri(Path::new(file)));
        out.push_str("\r\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_file_uris() {
        let path = Path::new("/tmp/hello world/naïve file.txt");
        let uri = path_to_file_uri(path);
        assert_eq!(uri, "file:///tmp/hello%20world/na%C3%AFve%20file.txt");
        assert_eq!(file_uri_to_path(&uri), Some(path.to_path_buf()));
        assert_eq!(
            file_uri_to_path("file://localhost/space%20here"),
            Some(PathBuf::from("/space here"))
        );
    }

    #[test]
    fn parses_uri_lists() {
        let list = "# comment\r\nfile:///tmp/a%20b\r\n\r\nfile:///tmp/c\r\n";
        assert_eq!(parse_uri_list(list), vec!["/tmp/a b", "/tmp/c"]);
        assert_eq!(
            uri_list_from_paths(&["/tmp/a b".to_string(), "/tmp/c".to_string()]),
            "file:///tmp/a%20b\r\nfile:///tmp/c\r\n"
        );
    }
}
