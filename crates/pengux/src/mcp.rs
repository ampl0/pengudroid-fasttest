//! Model Context Protocol server over stdio (newline-delimited JSON-RPC 2.0).
//!
//! Exposes the live session (agent command file, frame dump directory, launch
//! log, virtual device profile) as MCP tools. No third-party MCP SDK: the
//! protocol surface needed by agents is small and implemented directly so the
//! binary stays dependency-light.

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::cmd::{send_command, SessionPaths};
use crate::device::DeviceProfile;

#[derive(Debug, Clone, Default)]
pub struct McpConfig {
    pub session: Option<SessionPaths>,
    pub frame_dir: Option<PathBuf>,
    pub log: Option<PathBuf>,
    pub device_profile: Option<PathBuf>,
}

fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
}

impl McpConfig {
    pub fn from_env_and_args(args: &[String]) -> Result<McpConfig, String> {
        let mut cfg = McpConfig {
            frame_dir: env_path("PENGUX_FRAME_DIR"),
            log: env_path("PENGUX_LAUNCH_LOG"),
            device_profile: env_path("PENGUDROID_DEVICE_PROFILE"),
            ..Default::default()
        };
        let mut cmd_file: Option<PathBuf> = env_path("PENGUDROID_AGENT_CMD");
        let mut out_file: Option<PathBuf> = env_path("PENGUDROID_AGENT_OUT");
        let mut i = 0;
        while i < args.len() {
            let arg = args[i].as_str();
            let needs_value = matches!(
                arg,
                "--cmd-file" | "--out-file" | "--frame-dir" | "--log" | "--device-profile"
            );
            if needs_value {
                i += 1;
                let value = args
                    .get(i)
                    .ok_or_else(|| format!("{arg} needs a value"))?
                    .clone();
                match arg {
                    "--cmd-file" => cmd_file = Some(PathBuf::from(value)),
                    "--out-file" => out_file = Some(PathBuf::from(value)),
                    "--frame-dir" => cfg.frame_dir = Some(PathBuf::from(value)),
                    "--log" => cfg.log = Some(PathBuf::from(value)),
                    "--device-profile" => cfg.device_profile = Some(PathBuf::from(value)),
                    _ => unreachable!(),
                }
            } else if arg == "--help" || arg == "-h" {
                return Err("usage: pengux mcp [--cmd-file PATH] [--out-file PATH] [--frame-dir DIR] [--log FILE] [--device-profile FILE]".into());
            } else {
                return Err(format!("unknown mcp argument: {arg}"));
            }
            i += 1;
        }
        if let Some(cmd) = cmd_file {
            let out = out_file.unwrap_or_else(|| {
                let mut s = cmd.as_os_str().to_os_string();
                s.push(".out");
                PathBuf::from(s)
            });
            cfg.session = Some(SessionPaths { cmd, out });
        }
        Ok(cfg)
    }

    fn profile_path(&self) -> PathBuf {
        self.device_profile
            .clone()
            .unwrap_or_else(pengudroid_proto::device_profile_path)
    }
}

fn b64(data: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 63) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 63) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

pub fn latest_frame(dir: &Path) -> Result<PathBuf, String> {
    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
    let entries = std::fs::read_dir(dir).map_err(|e| format!("cannot read frame dir {}: {e}", dir.display()))?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("ppm") {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        if !meta.is_file() {
            continue;
        }
        let modified = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
        if best.as_ref().is_none_or(|(t, _)| modified >= *t) {
            best = Some((modified, path));
        }
    }
    best.map(|(_, p)| p)
        .ok_or_else(|| format!("no .ppm frames in {} yet", dir.display()))
}

fn run_agent_cmd(cfg: &McpConfig, command: &str, timeout_ms: u64) -> Result<String, String> {
    let paths = cfg
        .session
        .as_ref()
        .ok_or("no live session: set PENGUDROID_AGENT_CMD/--cmd-file first")?;
    let ack = send_command(paths, command, Duration::from_millis(timeout_ms))?;
    if ack.status == "ok" {
        Ok(ack.detail)
    } else {
        Err(format!("{}: {}", ack.status, ack.detail))
    }
}

fn args_f32(args: &Value, key: &str) -> Result<f32, String> {
    args.get(key)
        .and_then(Value::as_f64)
        .map(|v| v as f32)
        .ok_or_else(|| format!("missing numeric argument {key:?}"))
}

fn tool_defs() -> Value {
    json!([
        {
            "name": "apk_triage",
            "description": "Static APK triage without an Android runtime: manifest, DEX classes, native ELF libs, WebView hint, warnings. Sub-second.",
            "inputSchema": {"type": "object", "properties": {"path": {"type": "string"}}, "required": ["path"]}
        },
        {
            "name": "device_state",
            "description": "Read the virtual device profile (SIM, radio, call state, IMEI, network).",
            "inputSchema": {"type": "object", "properties": {}}
        },
        {
            "name": "device_set",
            "description": "Update virtual device state live. Telephony: radio (on/off), call (idle/ringing/offhook), sim (on/off), imei, meid, device_id, network (lte/nr/...), data (connected/disconnected/...). Sensors (read by native NDK/SDL apps): motion (none/idle/drive/shake), accel/gyro/mag/gravity/linear/rotation as x,y,z; light, proximity, pressure, humidity, temperature as numbers.",
            "inputSchema": {"type": "object", "properties": {
                "radio": {"type": "string"}, "call": {"type": "string"}, "sim": {"type": "boolean"},
                "imei": {"type": "string"}, "meid": {"type": "string"}, "device_id": {"type": "string"},
                "network": {"type": "string"}, "data": {"type": "string"},
                "motion": {"type": "string"}, "accel": {"type": "string"}, "gyro": {"type": "string"}, "mag": {"type": "string"},
                "gravity": {"type": "string"}, "linear": {"type": "string"}, "rotation": {"type": "string"},
                "light": {"type": "string"}, "proximity": {"type": "string"}, "pressure": {"type": "string"},
                "humidity": {"type": "string"}, "temperature": {"type": "string"}
            }}
        },
        {
            "name": "screenshot",
            "description": "Return the newest guest frame (PPM from PENGUDROID_DUMP_FRAME) as a PNG image plus metadata.",
            "inputSchema": {"type": "object", "properties": {"save": {"type": "string", "description": "optional host path to write the PNG"}}}
        },
        {
            "name": "tap",
            "description": "Tap at guest pixel coordinates (down + up).",
            "inputSchema": {"type": "object", "properties": {"x": {"type": "number"}, "y": {"type": "number"}}, "required": ["x", "y"]}
        },
        {
            "name": "longpress",
            "description": "Press and hold at guest pixel coordinates.",
            "inputSchema": {"type": "object", "properties": {"x": {"type": "number"}, "y": {"type": "number"}, "ms": {"type": "number"}}, "required": ["x", "y"]}
        },
        {
            "name": "swipe",
            "description": "Swipe from (x1,y1) to (x2,y2) over the given duration.",
            "inputSchema": {"type": "object", "properties": {"x1": {"type": "number"}, "y1": {"type": "number"}, "x2": {"type": "number"}, "y2": {"type": "number"}, "ms": {"type": "number"}}, "required": ["x1", "y1", "x2", "y2"]}
        },
        {
            "name": "key",
            "description": "Inject a Linux evdev keycode (e.g. 28 Enter, 42 Shift, 158 Back), optionally just down or up.",
            "inputSchema": {"type": "object", "properties": {"keycode": {"type": "integer"}, "state": {"type": "string", "enum": ["down", "up"]}}, "required": ["keycode"]}
        },
        {
            "name": "back",
            "description": "Press Android Back (Linux keycode 158).",
            "inputSchema": {"type": "object", "properties": {}}
        },
        {
            "name": "text",
            "description": "Type Unicode text into the focused field via InputConnection (ASCII key-event fallback if no editor connection).",
            "inputSchema": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}
        },
        {
            "name": "click_text",
            "description": "Find a visible widget by its text and tap its centre.",
            "inputSchema": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}
        },
        {
            "name": "ui_dump",
            "description": "Trigger the apphost view-tree dump and return the new `views:` lines from the launch log.",
            "inputSchema": {"type": "object", "properties": {"verbose": {"type": "boolean"}}}
        },
        {
            "name": "wait",
            "description": "Wait a bounded number of milliseconds (max 60000) for animations/rendering.",
            "inputSchema": {"type": "object", "properties": {"ms": {"type": "number"}}, "required": ["ms"]}
        }
    ])
}

fn ui_dump(cfg: &McpConfig, verbose: bool) -> Result<String, String> {
    let log_path = cfg.log.as_ref().ok_or("ui_dump needs the launch log: set PENGUX_LAUNCH_LOG/--log")?;
    let before = std::fs::metadata(log_path).map(|m| m.len()).unwrap_or(0);
    let cmd = if verbose { "probe verbose" } else { "probe" };
    run_agent_cmd(cfg, cmd, 4000)?;
    // stdout from the apphost is line-buffered; give the last view lines a
    // moment to land in the log after the ack.
    let deadline = Instant::now() + Duration::from_millis(800);
    let mut collected;
    loop {
        let bytes = std::fs::read(log_path).unwrap_or_default();
        let start = (before as usize).min(bytes.len());
        let delta = String::from_utf8_lossy(&bytes[start..]);
        let lines: Vec<&str> = delta
            .lines()
            .filter(|l| l.starts_with("views:") || l.contains("views: root"))
            .collect();
        collected = lines.join("\n");
        let saw_ack = delta.contains("agent: ack");
        if saw_ack && !collected.is_empty() {
            break;
        }
        if Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    if collected.is_empty() {
        Ok("(probe acked, but no new views: lines were found in the launch log — is --log the apphost stdout file?)".into())
    } else {
        Ok(collected)
    }
}

fn call_tool(cfg: &McpConfig, name: &str, args: &Value) -> Result<String, String> {
    match name {
        "apk_triage" => {
            let path = args
                .get("path")
                .and_then(Value::as_str)
                .ok_or("apk_triage needs a path")?;
            let report = crate::triage::analyse(Path::new(path))?;
            serde_json::to_string_pretty(&report.to_json()).map_err(|e| e.to_string())
        }
        "device_state" => {
            let p = DeviceProfile::load_from(&cfg.profile_path());
            Ok(serde_json::to_string_pretty(&p.to_json()).unwrap())
        }
        "device_set" => {
            let path = cfg.profile_path();
            let mut p = if path.exists() { DeviceProfile::load_from(&path) } else { DeviceProfile::default() };
            let obj = args.as_object().ok_or("device_set expects an object")?;
            p.apply_json(obj)?;
            p.save_to(&path)?;
            Ok(serde_json::to_string_pretty(&p.to_json()).unwrap())
        }
        "screenshot" => {
            let dir = cfg
                .frame_dir
                .as_ref()
                .ok_or("screenshot needs a frame directory: set PENGUX_FRAME_DIR/--frame-dir")?;
            let frame = latest_frame(dir)?;
            let ppm = std::fs::read(&frame).map_err(|e| format!("cannot read {}: {e}", frame.display()))?;
            let png = crate::png::ppm_to_png(&ppm)?;
            let (w, h) = crate::png::png_info(&png).ok_or("internal PNG encode failure")?;
            if let Some(save) = args.get("save").and_then(Value::as_str) {
                if let Some(parent) = Path::new(save).parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                std::fs::write(save, &png).map_err(|e| format!("cannot write {save}: {e}"))?;
            }
            let meta = json!({
                "frame": frame.display().to_string(),
                "width": w,
                "height": h,
                "png_bytes": png.len(),
                "saved": args.get("save").and_then(Value::as_str),
            });
            // Returned as structured JSON; the server loop wraps it into MCP
            // text + image content blocks.
            Ok(json!({"__image__": b64(&png), "__meta__": meta}).to_string())
        }
        "tap" => {
            let x = args_f32(args, "x")?;
            let y = args_f32(args, "y")?;
            run_agent_cmd(cfg, &format!("tap {x} {y}"), 3000)
        }
        "longpress" => {
            let x = args_f32(args, "x")?;
            let y = args_f32(args, "y")?;
            let ms = args.get("ms").and_then(Value::as_u64).unwrap_or(600);
            run_agent_cmd(cfg, &format!("longpress {x} {y} {ms}"), 4000)
        }
        "swipe" => {
            let x1 = args_f32(args, "x1")?;
            let y1 = args_f32(args, "y1")?;
            let x2 = args_f32(args, "x2")?;
            let y2 = args_f32(args, "y2")?;
            let ms = args.get("ms").and_then(Value::as_u64).unwrap_or(300);
            run_agent_cmd(cfg, &format!("swipe {x1} {y1} {x2} {y2} {ms}"), 5000)
        }
        "key" => {
            let code = args
                .get("keycode")
                .and_then(Value::as_u64)
                .ok_or("key needs an integer keycode")?;
            let cmd = match args.get("state").and_then(Value::as_str) {
                Some(state @ ("down" | "up")) => format!("key {code} {state}"),
                Some(other) => return Err(format!("unknown key state {other:?}")),
                None => format!("key {code}"),
            };
            run_agent_cmd(cfg, &cmd, 3000)
        }
        "back" => run_agent_cmd(cfg, "back", 3000),
        "text" => {
            let text = args.get("text").and_then(Value::as_str).ok_or("text needs a string")?;
            if text.contains('\n') || text.contains('\r') {
                return Err("text tool accepts one line; use key 28 for Enter".into());
            }
            run_agent_cmd(cfg, &format!("text {text}"), 15_000)
        }
        "click_text" => {
            let text = args.get("text").and_then(Value::as_str).ok_or("click_text needs text")?;
            if text.contains('\n') || text.contains('\r') {
                return Err("click_text label must be one line".into());
            }
            run_agent_cmd(cfg, &format!("click_text {text}"), 4000)
        }
        "ui_dump" => {
            let verbose = args.get("verbose").and_then(Value::as_bool).unwrap_or(true);
            ui_dump(cfg, verbose)
        }
        "wait" => {
            let ms = args.get("ms").and_then(Value::as_u64).ok_or("wait needs ms")?.min(60_000);
            std::thread::sleep(Duration::from_millis(ms));
            Ok(format!("waited {ms} ms"))
        }
        other => Err(format!("unknown tool: {other}")),
    }
}

fn success(id: Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

fn rpc_error(id: Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

/// Handle one JSON-RPC request. Returns `None` for notifications.
pub fn handle_request(cfg: &McpConfig, req: &Value) -> Option<Value> {
    let id = req.get("id").cloned();
    let method = req.get("method").and_then(Value::as_str).unwrap_or("");
    if method.starts_with("notifications/") || id.is_none() {
        return None;
    }
    let id = id.unwrap_or(Value::Null);
    let params = req.get("params").cloned().unwrap_or_else(|| json!({}));
    match method {
        "initialize" => {
            let version = params
                .get("protocolVersion")
                .and_then(Value::as_str)
                .unwrap_or("2024-11-05");
            Some(success(
                id,
                json!({
                    "protocolVersion": version,
                    "capabilities": {"tools": {"listChanged": false}},
                    "serverInfo": {"name": "pengux", "version": env!("CARGO_PKG_VERSION")}
                }),
            ))
        }
        "ping" => Some(success(id, json!({}))),
        "tools/list" => Some(success(id, json!({"tools": tool_defs()}))),
        "tools/call" => {
            let name = match params.get("name").and_then(Value::as_str) {
                Some(n) => n,
                None => return Some(rpc_error(id, -32602, "tools/call needs params.name")),
            };
            let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            match call_tool(cfg, name, &args) {
                Ok(text) => {
                    // Screenshot returns a special JSON envelope with PNG base64.
                    if let Ok(env) = serde_json::from_str::<Value>(&text) {
                        if let (Some(img), Some(meta)) = (
                            env.get("__image__").and_then(Value::as_str),
                            env.get("__meta__").cloned(),
                        ) {
                            return Some(success(
                                id,
                                json!({
                                    "content": [
                                        {"type": "text", "text": serde_json::to_string(&meta).unwrap()},
                                        {"type": "image", "data": img, "mimeType": "image/png"}
                                    ],
                                    "isError": false
                                }),
                            ));
                        }
                    }
                    Some(success(
                        id,
                        json!({"content": [{"type": "text", "text": text}], "isError": false}),
                    ))
                }
                Err(e) => Some(success(
                    id,
                    json!({"content": [{"type": "text", "text": e}], "isError": true}),
                )),
            }
        }
        other => Some(rpc_error(id, -32601, &format!("method not found: {other}"))),
    }
}

pub fn serve(cfg: McpConfig) -> i32 {
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let response = match serde_json::from_str::<Value>(&line) {
            Ok(req) => handle_request(&cfg, &req),
            Err(e) => Some(rpc_error(Value::Null, -32700, &format!("parse error: {e}"))),
        };
        if let Some(resp) = response {
            if writeln!(out, "{}", serde_json::to_string(&resp).unwrap()).is_err() {
                break;
            }
            let _ = out.flush();
        }
    }
    0
}

pub fn run(args: &[String]) -> i32 {
    match McpConfig::from_env_and_args(args) {
        Ok(cfg) => {
            // Log only to stderr: stdout is the JSON-RPC channel.
            eprintln!(
                "pengux mcp: session={} frames={} log={} profile={}",
                cfg.session.as_ref().map(|s| s.cmd.display().to_string()).unwrap_or_else(|| "(none)".into()),
                cfg.frame_dir.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| "(none)".into()),
                cfg.log.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| "(none)".into()),
                cfg.profile_path().display()
            );
            serve(cfg)
        }
        Err(e) => {
            eprintln!("pengux mcp: {e}");
            2
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_rfc_vectors() {
        assert_eq!(b64(b""), "");
        assert_eq!(b64(b"f"), "Zg==");
        assert_eq!(b64(b"fo"), "Zm8=");
        assert_eq!(b64(b"foo"), "Zm9v");
        assert_eq!(b64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn initialize_and_tools_list_work() {
        let cfg = McpConfig::default();
        let init = handle_request(
            &cfg,
            &json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}),
        )
        .unwrap();
        assert_eq!(init["result"]["protocolVersion"], "2025-06-18");
        assert_eq!(init["result"]["serverInfo"]["name"], "pengux");
        let list = handle_request(&cfg, &json!({"jsonrpc":"2.0","id":2,"method":"tools/list"})).unwrap();
        let names: Vec<&str> = list["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|t| t["name"].as_str())
            .collect();
        for expected in ["apk_triage", "screenshot", "tap", "swipe", "text", "ui_dump", "device_set"] {
            assert!(names.contains(&expected), "missing tool {expected}");
        }
        assert!(handle_request(&cfg, &json!({"jsonrpc":"2.0","method":"notifications/initialized"})).is_none());
    }

    #[test]
    fn device_set_and_state_roundtrip_through_temp_profile() {
        let dir = std::env::temp_dir().join(format!("pengux-mcp-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let profile = dir.join("device.profile");
        let cfg = McpConfig { device_profile: Some(profile.clone()), ..Default::default() };
        let set = handle_request(
            &cfg,
            &json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{
                "name":"device_set","arguments":{"call":"ringing","sim":true,"radio":true,"imei":"350000000000001"}
            }}),
        )
        .unwrap();
        assert_eq!(set["result"]["isError"], false);
        let state = handle_request(
            &cfg,
            &json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"device_state","arguments":{}}}),
        )
        .unwrap();
        let text = state["result"]["content"][0]["text"].as_str().unwrap();
        let parsed: Value = serde_json::from_str(text).unwrap();
        assert_eq!(parsed["call_state"], "ringing");
        assert_eq!(parsed["has_icc"], true);
        assert_eq!(parsed["imei"], "350000000000001");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unknown_method_and_tool_errors_are_clean() {
        let cfg = McpConfig::default();
        let unknown = handle_request(&cfg, &json!({"jsonrpc":"2.0","id":9,"method":"no/such"})).unwrap();
        assert_eq!(unknown["error"]["code"], -32601);
        let bad_tool = handle_request(
            &cfg,
            &json!({"jsonrpc":"2.0","id":10,"method":"tools/call","params":{"name":"tap","arguments":{}}}),
        )
        .unwrap();
        assert_eq!(bad_tool["result"]["isError"], true);
    }
}
