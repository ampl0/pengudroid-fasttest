//! Client for the apphost's live agent command file.
//!
//! `pengux cmd` appends one line (`<id>|<command>`) to `PENGUDROID_AGENT_CMD`
//! and waits for the matching `ack <id> <status> <detail>` in
//! `PENGUDROID_AGENT_OUT` (default `<cmd-file>.out`).

use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

static COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone)]
pub struct SessionPaths {
    pub cmd: PathBuf,
    pub out: PathBuf,
}

impl SessionPaths {
    pub fn resolve(cmd_arg: Option<&str>, out_arg: Option<&str>) -> Result<SessionPaths, String> {
        let cmd = match cmd_arg.map(PathBuf::from) {
            Some(p) => p,
            None => std::env::var_os("PENGUDROID_AGENT_CMD")
                .filter(|s| !s.is_empty())
                .map(PathBuf::from)
                .ok_or("no agent command file: set PENGUDROID_AGENT_CMD or pass --file")?,
        };
        let out = match out_arg.map(PathBuf::from) {
            Some(p) => p,
            None => std::env::var_os("PENGUDROID_AGENT_OUT")
                .filter(|s| !s.is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| {
                    let mut s = cmd.as_os_str().to_os_string();
                    s.push(".out");
                    PathBuf::from(s)
                }),
        };
        Ok(SessionPaths { cmd, out })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ack {
    pub id: String,
    pub status: String,
    pub detail: String,
}

fn next_id() -> String {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("c{}-{}-{}", std::process::id(), n, nanos % 1_000_000_000)
}

fn read_text(path: &Path) -> String {
    let mut f = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(_) => return String::new(),
    };
    let mut s = String::new();
    let _ = f.read_to_string(&mut s);
    s
}

/// Wait for an ack with `id` in the output file. Returns `Ok(None)` on timeout.
pub fn wait_for_ack(out_path: &Path, id: &str, timeout: Duration) -> Result<Option<Ack>, String> {
    let prefix = format!("ack {id} ");
    let deadline = Instant::now() + timeout;
    loop {
        let text = read_text(out_path);
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix(&prefix) {
                let (status, detail) = match rest.split_once(' ') {
                    Some((s, d)) => (s.to_string(), d.to_string()),
                    None => (rest.to_string(), String::new()),
                };
                return Ok(Some(Ack { id: id.to_string(), status, detail }));
            }
        }
        if Instant::now() >= deadline {
            return Ok(None);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Append a command and wait for its acknowledgement.
pub fn send_command(paths: &SessionPaths, command: &str, timeout: Duration) -> Result<Ack, String> {
    let command = command.trim();
    if command.is_empty() {
        return Err("empty command".into());
    }
    if command.contains('\n') || command.contains('\r') {
        return Err("command must be a single line".into());
    }
    let id = next_id();
    let line = format!("{id}|{command}\n");
    if let Some(parent) = paths.cmd.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&paths.cmd)
        .map_err(|e| format!("cannot open {}: {e}", paths.cmd.display()))?;
    f.write_all(line.as_bytes())
        .and_then(|_| f.flush())
        .map_err(|e| format!("cannot write {}: {e}", paths.cmd.display()))?;
    match wait_for_ack(&paths.out, &id, timeout)? {
        Some(ack) => Ok(ack),
        None => Err(format!(
            "timed out after {} ms waiting for ack of {id} in {} (is the apphost running with PENGUDROID_AGENT_CMD?)",
            timeout.as_millis(),
            paths.out.display()
        )),
    }
}

fn append_without_wait(paths: &SessionPaths, command: &str) -> Result<String, String> {
    let command = command.trim();
    if command.is_empty() || command.contains('\n') || command.contains('\r') {
        return Err("command must be one non-empty line".into());
    }
    let id = next_id();
    let line = format!("{id}|{command}\n");
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&paths.cmd)
        .map_err(|e| format!("cannot open {}: {e}", paths.cmd.display()))?;
    f.write_all(line.as_bytes())
        .map_err(|e| format!("cannot write {}: {e}", paths.cmd.display()))?;
    Ok(id)
}

pub fn run(args: &[String]) -> i32 {
    let mut cmd_arg: Option<String> = None;
    let mut out_arg: Option<String> = None;
    let mut timeout_ms: u64 = 5000;
    let mut wait = true;
    let mut words: Vec<String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--file" => {
                i += 1;
                cmd_arg = args.get(i).cloned();
            }
            "--out" => {
                i += 1;
                out_arg = args.get(i).cloned();
            }
            "--timeout-ms" => {
                i += 1;
                timeout_ms = args.get(i).and_then(|v| v.parse().ok()).unwrap_or(5000);
            }
            "--no-wait" => wait = false,
            "-h" | "--help" => {
                eprintln!("usage: pengux cmd [--file PATH] [--out PATH] [--timeout-ms N] [--no-wait] <tap x y | longpress x y [ms] | swipe x1 y1 x2 y2 [ms] | key code [down|up] | text STR | click_text LABEL | probe [verbose] | back | ping>");
                return 0;
            }
            other => words.push(other.to_string()),
        }
        i += 1;
    }
    if words.is_empty() {
        eprintln!("pengux cmd: missing command");
        return 2;
    }
    let paths = match SessionPaths::resolve(cmd_arg.as_deref(), out_arg.as_deref()) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("pengux cmd: {e}");
            return 2;
        }
    };
    let command = words.join(" ");
    if !wait {
        match append_without_wait(&paths, &command) {
            Ok(id) => {
                println!("{id}");
                return 0;
            }
            Err(e) => {
                eprintln!("pengux cmd: {e}");
                return 1;
            }
        }
    }
    match send_command(&paths, &command, Duration::from_millis(timeout_ms)) {
        Ok(ack) => {
            println!("{} {}", ack.status, ack.detail);
            match ack.status.as_str() {
                "ok" => 0,
                "notfound" => 1,
                _ => 2,
            }
        }
        Err(e) => {
            eprintln!("pengux cmd: {e}");
            3
        }
    }
}

/// Convenience used by MCP and tests: check that the output file is readable.
#[allow(dead_code)]
pub fn out_size(paths: &SessionPaths) -> u64 {
    let mut f = match std::fs::File::open(&paths.out) {
        Ok(f) => f,
        Err(_) => return 0,
    };
    let _ = f.seek(SeekFrom::End(0));
    f.metadata().map(|m| m.len()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_for_matching_ack_only() {
        let dir = std::env::temp_dir().join(format!("pengux-cmd-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let out = dir.join("agent.cmd.out");
        let _ = std::fs::write(&out, "ack other ok tap\nack c42 ok tap 1 2\n");
        let ack = wait_for_ack(&out, "c42", Duration::from_millis(50)).unwrap().unwrap();
        assert_eq!(ack.status, "ok");
        assert_eq!(ack.detail, "tap 1 2");
        assert!(wait_for_ack(&out, "missing", Duration::from_millis(20)).unwrap().is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_multiline_commands() {
        let paths = SessionPaths { cmd: PathBuf::from("/tmp/x.cmd"), out: PathBuf::from("/tmp/x.out") };
        assert!(send_command(&paths, "tap 1 2\nprobe", Duration::from_millis(10)).is_err());
        assert!(append_without_wait(&paths, "tap 1 2\nprobe").is_err());
    }
}
