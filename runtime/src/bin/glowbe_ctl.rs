//! `glowbe-ctl`: lightweight safe HTTP/1.1 CLI & stdio MCP bridge for Glowbe v2.

use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;

fn base_url() -> String {
    std::env::var("GLOWBE_URL").unwrap_or_else(|_| "http://127.0.0.1:8748".into())
}

async fn http_req(method: &str, path: &str, body: Option<Vec<u8>>) -> Result<(u16, Vec<u8>)> {
    let base = base_url();
    let stripped = base
        .strip_prefix("http://")
        .ok_or_else(|| anyhow::anyhow!("GLOWBE_URL must start with http:// (got {base})"))?;
    let (host_port, base_path) = match stripped.split_once('/') {
        Some((hp, bp)) => (hp, format!("/{}", bp.trim_end_matches('/'))),
        None => (stripped, String::new()),
    };
    let full_path = format!("{base_path}{path}");
    let mut stream = TcpStream::connect(host_port)
        .await
        .with_context(|| format!("connect {host_port}"))?;

    let payload = body.unwrap_or_default();
    let mut req =
        format!("{method} {full_path} HTTP/1.1\r\nHost: {host_port}\r\nConnection: close\r\n");
    if !payload.is_empty() {
        req.push_str(&format!(
            "Content-Type: application/json\r\nContent-Length: {}\r\n",
            payload.len()
        ));
    }
    req.push_str("\r\n");
    stream.write_all(req.as_bytes()).await?;
    if !payload.is_empty() {
        stream.write_all(&payload).await?;
    }
    stream.flush().await?;

    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).await?;

    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .context("malformed HTTP response")?;
    let head = std::str::from_utf8(&raw[..split]).context("non-UTF8 HTTP headers")?;
    let status: u16 = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse().ok())
        .context("missing HTTP status code")?;
    let is_chunked = head.lines().any(|l| {
        l.to_ascii_lowercase()
            .contains("transfer-encoding: chunked")
    });
    let body_raw = &raw[split + 4..];
    let body_out = if is_chunked {
        decode_chunked(body_raw)?
    } else {
        body_raw.to_vec()
    };
    Ok((status, body_out))
}

fn decode_chunked(mut src: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    while let Some(pos) = src.windows(2).position(|w| w == b"\r\n") {
        let len_str = std::str::from_utf8(&src[..pos])?
            .split(';')
            .next()
            .unwrap_or("")
            .trim();
        let len = usize::from_str_radix(len_str, 16)?;
        src = &src[pos + 2..];
        if len == 0 {
            break;
        }
        let take = len.min(src.len());
        out.extend_from_slice(&src[..take]);
        src = &src[take..];
        if src.starts_with(b"\r\n") {
            src = &src[2..];
        }
    }
    Ok(out)
}

async fn post_json(path: &str, body: Value) -> Result<Value> {
    let bytes = serde_json::to_vec(&body)?;
    let (status, resp_bytes) = http_req("POST", path, Some(bytes)).await?;
    let val: Value = serde_json::from_slice(&resp_bytes)
        .unwrap_or_else(|_| json!({ "raw": String::from_utf8_lossy(&resp_bytes) }));
    if status >= 400 {
        bail!("HTTP {status}: {}", serde_json::to_string_pretty(&val)?);
    }
    Ok(val)
}

async fn get_json(path: &str) -> Result<Value> {
    let (status, resp_bytes) = http_req("GET", path, None).await?;
    let val: Value = serde_json::from_slice(&resp_bytes)?;
    if status >= 400 {
        bail!("HTTP {status}: {}", serde_json::to_string_pretty(&val)?);
    }
    Ok(val)
}

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        print_usage();
        return Ok(());
    }

    let mut device = "default".to_string();
    let mut pos_args = Vec::new();
    let mut flags = std::collections::HashMap::<String, String>::new();
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if a == "--device" || a == "-d" {
            device = args.get(i + 1).context("--device requires value")?.clone();
            i += 2;
        } else if let Some(k) = a.strip_prefix("--") {
            let v = args.get(i + 1).cloned().unwrap_or_else(|| "true".into());
            flags.insert(k.to_string(), v);
            i += 2;
        } else {
            pos_args.push(a.clone());
            i += 1;
        }
    }

    let cmd = pos_args.first().map(String::as_str).unwrap_or("");
    match cmd {
        "devices" => {
            println!(
                "{}",
                serde_json::to_string_pretty(&get_json("/v2/devices").await?)?
            );
        }
        "catalog" => {
            println!(
                "{}",
                serde_json::to_string_pretty(&get_json("/v2/catalog").await?)?
            );
        }
        "scene" => {
            println!(
                "{}",
                serde_json::to_string_pretty(
                    &get_json(&format!("/v2/devices/{device}/scene")).await?
                )?
            );
        }
        "clear" => {
            let (status, _) =
                http_req("DELETE", &format!("/v2/devices/{device}/layers"), None).await?;
            println!("{{\"ok\": true, \"status\": {status}}}");
        }
        "brightness" => {
            let val: f64 = pos_args.get(1).context("brightness <0..1>")?.parse()?;
            let res = post_json(
                &format!("/v2/devices/{device}/brightness"),
                json!({ "brightness": val }),
            )
            .await?;
            println!("{}", serde_json::to_string_pretty(&res)?);
        }
        "state" => {
            let st = pos_args.get(1).context("state <idle|listening|thinking|working|speaking|waiting|success|warning|error|sleeping>")?;
            let mut body = json!({ "state": st });
            if let Some(t) = flags.get("theme") {
                body["theme"] = json!(t);
            }
            if let Some(p) = flags.get("palette") {
                body["palette"] = json!(p);
            }
            if let Some(m) = flags.get("message") {
                body["message"] = json!(m);
            }
            if let Some(ttl) = flags.get("ttl").and_then(|s| s.parse::<u64>().ok()) {
                body["ttlMs"] = json!(ttl);
            }
            let res = post_json(&format!("/v2/devices/{device}/agent/state"), body).await?;
            println!("{}", serde_json::to_string_pretty(&res)?);
        }
        "express" => {
            let emo = pos_args.get(1).context("express <emotion>")?;
            let mut body = json!({ "emotion": emo });
            if let Some(p) = flags.get("palette") {
                body["palette"] = json!(p);
            }
            if let Some(y) = flags.get("yaw").and_then(|s| s.parse::<f32>().ok()) {
                body["lookYawDeg"] = json!(y);
            }
            if let Some(p) = flags.get("pitch").and_then(|s| s.parse::<f32>().ok()) {
                body["lookPitchDeg"] = json!(p);
            }
            let res = post_json(&format!("/v2/devices/{device}/agent/express"), body).await?;
            println!("{}", serde_json::to_string_pretty(&res)?);
        }
        "notify" => {
            let msg = pos_args.get(1).cloned();
            let level = flags.get("level").cloned().unwrap_or_else(|| "info".into());
            let ttl = flags
                .get("ttl")
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(4500);
            let res = post_json(
                &format!("/v2/devices/{device}/agent/notify"),
                json!({ "message": msg, "level": level, "ttlMs": ttl }),
            )
            .await?;
            println!("{}", serde_json::to_string_pretty(&res)?);
        }
        "shader" => {
            let target = pos_args.get(1).context("shader <preset-or-file>")?;
            let code_or_preset = if std::path::Path::new(target).is_file() {
                std::fs::read_to_string(target)?
            } else {
                target.clone()
            };
            let id = flags.get("id").cloned().unwrap_or_else(|| "shader".into());
            let z = flags
                .get("z")
                .and_then(|s| s.parse::<i32>().ok())
                .unwrap_or(0);
            let res = post_json(
                &format!("/v2/devices/{device}/shader"),
                json!({ "id": id, "z": z, "codeOrPreset": code_or_preset }),
            )
            .await?;
            println!("{}", serde_json::to_string_pretty(&res)?);
        }
        "snapshot" => {
            let out_path = pos_args.get(1).context("snapshot <out.png>")?;
            let view = flags.get("view").map(String::as_str).unwrap_or("front");
            let yaw = flags.get("yaw").map(String::as_str).unwrap_or("0");
            let (status, bytes) = http_req(
                "GET",
                &format!("/v2/devices/{device}/snapshot.png?view={view}&yawOffsetDeg={yaw}"),
                None,
            )
            .await?;
            if status >= 400 {
                bail!("HTTP {status}: {}", String::from_utf8_lossy(&bytes));
            }
            std::fs::write(out_path, &bytes)?;
            println!("saved {out_path} ({} bytes)", bytes.len());
        }
        "mcp" => {
            let stdin = BufReader::new(tokio::io::stdin());
            let mut stdout = tokio::io::stdout();
            let mut lines = stdin.lines();
            while let Some(line) = lines.next_line().await? {
                let t = line.trim();
                if t.is_empty() {
                    continue;
                }
                let (status, resp) = http_req("POST", "/mcp", Some(t.as_bytes().to_vec())).await?;
                if status == 200 && !resp.is_empty() {
                    stdout.write_all(&resp).await?;
                    stdout.write_all(b"\n").await?;
                    stdout.flush().await?;
                }
            }
        }
        _ => print_usage(),
    }
    Ok(())
}

fn print_usage() {
    eprintln!(
        "glowbe-ctl — Glowbe v2 CLI\n\
         Usage:\n  \
           glowbe-ctl devices\n  \
           glowbe-ctl catalog\n  \
           glowbe-ctl scene [--device <id>]\n  \
           glowbe-ctl clear [--device <id>]\n  \
           glowbe-ctl brightness <0..1>\n  \
           glowbe-ctl state <idle|listening|thinking|working|speaking|waiting|success|warning|error|sleeping> [--theme agent|orb] [--palette ...] [--message ...]\n  \
           glowbe-ctl express <emotion> [--palette ...] [--yaw deg] [--pitch deg]\n  \
           glowbe-ctl notify <message> [--level info|success|warning|error] [--ttl ms]\n  \
           glowbe-ctl shader <preset-or-file> [--id name] [--z 0]\n  \
           glowbe-ctl snapshot <out.png> [--view front|equirect] [--yaw deg]\n  \
           glowbe-ctl mcp   (stdio MCP bridge to GLOWBE_URL/mcp)"
    );
}
