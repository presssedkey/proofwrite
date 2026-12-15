use std::env;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::thread;

fn main() {
    let mut args = env::args().skip(1);
    let port: u16 = args
        .next()
        .as_deref()
        .unwrap_or("8000")
        .parse()
        .unwrap_or_else(|_| {
            eprintln!("Usage: serve-site [port] [dir]");
            std::process::exit(1);
        });
    let root_arg = args.next().unwrap_or_else(|| "site".to_string());
    let root = fs::canonicalize(&root_arg).unwrap_or_else(|err| {
        eprintln!("Failed to open site directory '{root_arg}': {err}");
        std::process::exit(1);
    });

    let host = env::var("HOST").unwrap_or_else(|_| "127.0.0.1".to_string());
    let addr = format!("{host}:{port}");
    let listener = TcpListener::bind(&addr).unwrap_or_else(|err| {
        eprintln!("Failed to bind {addr}: {err}");
        std::process::exit(1);
    });

    println!("Serving {} at http://{addr}", root.display());

    for stream in listener.incoming() {
        match stream {
            Ok(stream) => {
                let root = root.clone();
                thread::spawn(move || handle_client(stream, &root));
            }
            Err(err) => eprintln!("Connection error: {err}"),
        }
    }
}

fn handle_client(mut stream: TcpStream, root: &Path) {
    let mut reader = BufReader::new(match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    });

    let mut request_line = String::new();
    if reader.read_line(&mut request_line).unwrap_or(0) == 0 {
        return;
    }

    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let raw_target = parts.next().unwrap_or("/");

    if method != "GET" && method != "HEAD" {
        let _ = write_response(&mut stream, "405 Method Not Allowed", "text/plain", b"Method Not Allowed", method == "HEAD");
        return;
    }

    let path_part = raw_target.split('?').next().unwrap_or("/");
    let decoded = percent_decode(path_part);

    let Some(rel_path) = sanitize_rel_path(&decoded) else {
        let _ = write_response(&mut stream, "403 Forbidden", "text/plain", b"Forbidden", method == "HEAD");
        return;
    };

    let candidate = root.join(&rel_path);
    if candidate.is_dir() && !decoded.ends_with('/') {
        let location = format!("{decoded}/");
        let resp = format!(
            "HTTP/1.1 301 Moved Permanently\r\nLocation: {location}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        );
        let _ = stream.write_all(resp.as_bytes());
        return;
    }

    let file_path = if candidate.is_dir() {
        candidate.join("index.html")
    } else {
        candidate
    };

    let Ok(canonical) = fs::canonicalize(&file_path) else {
        let _ = write_response(&mut stream, "404 Not Found", "text/plain; charset=utf-8", b"Not Found", method == "HEAD");
        return;
    };

    if !canonical.starts_with(root) || !canonical.is_file() {
        let _ = write_response(&mut stream, "403 Forbidden", "text/plain; charset=utf-8", b"Forbidden", method == "HEAD");
        return;
    }

    match fs::read(&canonical) {
        Ok(body) => {
            let mime = content_type(&canonical);
            let _ = write_response(&mut stream, "200 OK", mime, &body, method == "HEAD");
        }
        Err(_) => {
            let _ = write_response(&mut stream, "500 Internal Server Error", "text/plain", b"Internal Server Error", method == "HEAD");
        }
    }
}

fn write_response(
    stream: &mut TcpStream,
    status: &str,
    mime: &str,
    body: &[u8],
    head_only: bool,
) -> std::io::Result<()> {
    let header = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(header.as_bytes())?;
    if !head_only {
        stream.write_all(body)?;
    }
    Ok(())
}

fn sanitize_rel_path(url_path: &str) -> Option<PathBuf> {
    let trimmed = url_path.trim_start_matches('/');
    let mut out = PathBuf::new();
    for comp in Path::new(trimmed).components() {
        match comp {
            Component::Normal(seg) => out.push(seg),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(out)
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn content_type(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase().as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "application/javascript; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "xml" => "application/xml; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "sh" | "txt" | "md" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}
