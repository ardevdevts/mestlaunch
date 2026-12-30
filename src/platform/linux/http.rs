use std::io::{Read, Write};
use std::net::TcpStream;
use std::process::{Command, Stdio};
use std::time::Duration;

fn parse_url(url: &str) -> Result<(bool, String, String), String> {
    let (secure, rest) = if let Some(rest) = url.strip_prefix("https://") {
        (true, rest)
    } else if let Some(rest) = url.strip_prefix("http://") {
        (false, rest)
    } else {
        return Err(format!("unsupported URL: {url}"));
    };
    let (host, path) = match rest.find('/') {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, "/"),
    };
    if host.is_empty() {
        return Err(format!("missing host in URL: {url}"));
    }
    Ok((secure, host.to_string(), path.to_string()))
}

pub fn http_get(url: &str) -> Result<String, String> {
    let _ = parse_url(url)?;
    if let Some(curl) = super::find_program("curl") {
        let output = Command::new(curl)
            .arg("--location")
            .arg("--silent")
            .arg("--show-error")
            .arg("--fail")
            .arg("--connect-timeout")
            .arg("5")
            .arg("--max-time")
            .arg("10")
            .arg("--max-filesize")
            .arg("2000000")
            .arg(url)
            .stdin(Stdio::null())
            .output()
            .map_err(|error| format!("could not run curl: {error}"))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let detail = stderr.trim();
            return Err(if detail.is_empty() {
                format!("HTTP request failed for {url}")
            } else {
                format!("HTTP request failed for {url}: {detail}")
            });
        }
        return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
    }
    if let Some(wget) = super::find_program("wget") {
        let output = Command::new(wget)
            .arg("-q")
            .arg("-O")
            .arg("-")
            .arg("--timeout=10")
            .arg("--tries=1")
            .arg(url)
            .stdin(Stdio::null())
            .output()
            .map_err(|error| format!("could not run wget: {error}"))?;
        if output.status.success() {
            return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
        }
    }
    // Plain HTTP can be fetched directly when neither helper is installed.
    let (secure, host, path) = parse_url(url)?;
    if secure {
        return Err("no HTTPS client available (install curl or wget)".to_string());
    }
    http_get_plain(&host, &path)
}

fn http_get_plain(host: &str, path: &str) -> Result<String, String> {
    let mut stream = TcpStream::connect((host, 80))
        .map_err(|error| format!("could not connect to {host}: {error}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(8)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(8)));
    let request = format!(
        "GET {path} HTTP/1.1\r\nHost: {host}\r\nUser-Agent: Mestlauch/0.1\r\nConnection: close\r\nAccept-Encoding: identity\r\n\r\n"
    );
    stream
        .write_all(request.as_bytes())
        .map_err(|error| format!("could not send request for {host}: {error}"))?;
    let mut response = Vec::new();
    stream
        .take(2_000_000)
        .read_to_end(&mut response)
        .map_err(|error| format!("could not read response for {host}: {error}"))?;
    let Some(split) = response.windows(4).position(|window| window == b"\r\n\r\n") else {
        return Err(format!("invalid HTTP response for {host}"));
    };
    let body = &response[split + 4..];
    if response[..split].starts_with(b"HTTP/1.1 2") || response[..split].starts_with(b"HTTP/1.0 2")
    {
        Ok(String::from_utf8_lossy(body).into_owned())
    } else {
        Err(format!("HTTP request failed for {host}"))
    }
}
