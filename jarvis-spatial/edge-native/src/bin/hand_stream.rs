//! SSH transport for the spatial mouse. No model or camera access on the PC.
use serde_json::{json, Value};
use std::{
    io::{self, BufRead, Read, Write},
    net::TcpStream,
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
fn request(method: &str, path: &str, body: &[u8]) -> Result<Value, String> {
    let mut s =
        TcpStream::connect_timeout(&"127.0.0.1:8765".parse().unwrap(), Duration::from_secs(2))
            .map_err(|e| e.to_string())?;
    s.set_read_timeout(Some(Duration::from_secs(3)))
        .map_err(|e| e.to_string())?;
    write!(s,"{method} {path} HTTP/1.0\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",body.len()).map_err(|e|e.to_string())?;
    s.write_all(body).map_err(|e| e.to_string())?;
    let mut buf = Vec::new();
    s.take(65536)
        .read_to_end(&mut buf)
        .map_err(|e| e.to_string())?;
    let i = buf
        .windows(4)
        .position(|x| x == b"\r\n\r\n")
        .ok_or("bad HTTP")?;
    if !buf.starts_with(b"HTTP/1.0 200") && !buf.starts_with(b"HTTP/1.1 200") {
        return Err("HTTP error".into());
    }
    serde_json::from_slice(&buf[i + 4..]).map_err(|e| e.to_string())
}
fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .min(u64::MAX as u128) as u64
}
fn main() {
    thread::spawn(|| {
        for line in io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            let parts: Vec<_> = line.split_whitespace().collect();
            if parts.len() != 3
                || parts[0] != "ack"
                || !["disabled", "enabled", "dry-run", "lost", "error"].contains(&parts[2])
            {
                continue;
            }
            if let Ok(generation) = parts[1].parse::<u64>() {
                let data = json!({"generation":generation,"state":parts[2]}).to_string();
                let _ = request("POST", "/internal/client-state", data.as_bytes());
            }
        }
        std::process::exit(0)
    });
    let mut seq = 0u64;
    let mut last_seq = None;
    let mut last_control = None;
    let mut generation = 0u64;
    let mut leading = String::from("left");
    loop {
        let result = (|| -> Result<(), String> {
            let mut control = request("GET", "/api/controller", b"")?;
            generation = control["generation"].as_u64().ok_or("generation")?;
            leading = control["leading"].as_str().ok_or("leading")?.into();
            let mut requested = control["requested"].as_bool().ok_or("requested")?;
            let mut data = json!({"fresh":false});
            if requested {
                data = request("GET", "/api/hands?client=1", b"")?;
                control = data["control"].clone();
                generation = control["generation"].as_u64().ok_or("generation")?;
                leading = control["leading"].as_str().ok_or("leading")?.into();
                requested = control["requested"].as_bool().ok_or("requested")?;
            }
            if leading != "left" && leading != "right" {
                return Err("invalid hand".into());
            }
            let key = (generation, requested, leading.clone());
            let fresh = data["fresh"].as_bool().unwrap_or(false) && requested;
            let hands = if fresh {
                data["hands"].as_array().ok_or("hands")?.clone()
            } else {
                vec![]
            };
            let capture = if fresh {
                let n = data["sequence"].as_u64().ok_or("sequence")?;
                if Some(n) == last_seq && last_control.as_ref() == Some(&key) {
                    thread::sleep(Duration::from_millis(50));
                    return Ok(());
                }
                last_seq = Some(n);
                unix_ms().saturating_sub(data["age_ms"].as_u64().ok_or("age")?)
            } else {
                unix_ms()
            };
            if hands.len() > 2 {
                return Err("too many hands".into());
            }
            let mut line = format!(
                "v6 {seq} {capture} {generation} {} {leading} {}",
                if requested { 1 } else { 0 },
                hands.len()
            );
            for h in &hands {
                let side = h["side"].as_str().ok_or("side")?;
                if side != "left" && side != "right" {
                    return Err("side".into());
                }
                let n = |k: &str| {
                    h[k].as_f64()
                        .filter(|x| x.is_finite())
                        .ok_or_else(|| format!("invalid {k}"))
                };
                line.push_str(&format!(
                    " {side} {:.6} {:.6} {:.6} {:.6}",
                    n("x")?,
                    n("y")?,
                    n("pinch")?,
                    n("confidence")?
                ));
            }
            let settings = &control["settings"];
            for field in ["left", "top", "right", "bottom", "smoothing"] {
                let value = settings[field]
                    .as_f64()
                    .filter(|v| v.is_finite())
                    .ok_or("missing settings")?;
                line.push_str(&format!(" {value:.6}"));
            }
            line.push_str(&format!(
                " {} {}",
                if settings["mirror"].as_bool().ok_or("mirror")? {
                    1
                } else {
                    0
                },
                settings["drag_delay_ms"].as_u64().ok_or("drag delay")?
            ));
            for field in ["pinch_on", "pinch_off"] {
                let value = settings[field]
                    .as_f64()
                    .filter(|v| v.is_finite())
                    .ok_or("missing pinch settings")?;
                line.push_str(&format!(" {value:.6}"));
            }
            line.push_str(&format!(
                " {}",
                settings["timeout_ms"].as_u64().ok_or("missing timeout")?
            ));
            println!("{line}");
            seq += 1;
            last_control = Some(key);
            if !fresh {
                thread::sleep(Duration::from_millis(300))
            }
            Ok(())
        })();
        if let Err(e) = result {
            println!("v3 {seq} {} {generation} 0 {leading} 0", unix_ms());
            seq += 1;
            eprintln!("hand stream: {e}");
            thread::sleep(Duration::from_millis(300));
        }
    }
}
