//! `pengux` command line: triage, device, cmd, shot, mcp.

use std::path::{Path, PathBuf};

use pengux::{cmd, device, mcp, png, triage};

fn help() {
    eprintln!(
        "pengux {} — agent-native UX layer for PenguDroid\n\
         \n\
         USAGE:\n\
         \x20 pengux triage <app.apk> [--json]          static APK triage (no runtime, no SDK)\n\
         \x20 pengux device [--file P] show [--json]     print virtual device profile (SIM/call/IMEI/network/sensors)\n\
         \x20 pengux device [--file P] set [flags]       update profile live (daemon reads it per telephony call)\n\
         \x20   flags: --reset --radio on|off --call idle|ringing|offhook --sim on|off\n\
         \x20          --imei N --meid N --device-id N --network lte|nr|... --data connected|...\n\
         \x20          --motion none|idle|drive|shake --accel x,y,z --gyro x,y,z --mag x,y,z\n\
         \x20          --gravity x,y,z --linear x,y,z --rotation x,y,z --light lux\n\
         \x20          --proximity cm --pressure hPa --humidity % --temperature C\n\
         \x20 pengux cmd [--file P] [--out P] [--timeout-ms N] <command>\n\
         \x20                                              live tap/longpress/swipe/key/text/click_text/probe/back/ping\n\
         \x20 pengux shot --frame-dir DIR --out out.png   convert newest guest frame (PPM) to PNG\n\
         \x20 pengux mcp [--cmd-file P] [--out-file P] [--frame-dir D] [--log F] [--device-profile P]\n\
         \x20                                              MCP stdio server for AI agents\n\
         \n\
         Environment: PENGUDROID_AGENT_CMD, PENGUDROID_AGENT_OUT, PENGUX_FRAME_DIR,\n\
         PENGUX_LAUNCH_LOG, PENGUDROID_DEVICE_PROFILE",
        env!("CARGO_PKG_VERSION")
    );
}

fn run_triage(args: &[String]) -> i32 {
    let json = args.iter().any(|a| a == "--json");
    let Some(path) = args.iter().find(|a| !a.starts_with("--")) else {
        eprintln!("pengux triage: missing APK path");
        return 2;
    };
    match triage::analyse(Path::new(path)) {
        Ok(report) => {
            if json {
                println!("{}", serde_json::to_string_pretty(&report.to_json()).unwrap());
            } else {
                print!("{}", report.render_text());
            }
            0
        }
        Err(e) => {
            eprintln!("pengux triage: {e}");
            1
        }
    }
}

fn run_shot(args: &[String]) -> i32 {
    let mut frame_dir: Option<String> = None;
    let mut frame: Option<String> = None;
    let mut out: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--frame-dir" | "--dir" => {
                i += 1;
                frame_dir = args.get(i).cloned();
            }
            "--frame" => {
                i += 1;
                frame = args.get(i).cloned();
            }
            "--out" | "-o" => {
                i += 1;
                out = args.get(i).cloned();
            }
            other => {
                eprintln!("pengux shot: unknown argument {other:?}");
                return 2;
            }
        }
        i += 1;
    }
    let Some(out) = out else {
        eprintln!("pengux shot: --out PNG is required");
        return 2;
    };
    let frame_path = match (frame, frame_dir) {
        (Some(f), _) => PathBuf::from(f),
        (None, Some(dir)) => match mcp::latest_frame(Path::new(&dir)) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("pengux shot: {e}");
                return 1;
            }
        },
        (None, None) => {
            let dir = std::env::var_os("PENGUX_FRAME_DIR").map(PathBuf::from);
            match dir {
                Some(d) => match mcp::latest_frame(&d) {
                    Ok(p) => p,
                    Err(e) => {
                        eprintln!("pengux shot: {e}");
                        return 1;
                    }
                },
                None => {
                    eprintln!("pengux shot: pass --frame-dir DIR, --frame FILE, or set PENGUX_FRAME_DIR");
                    return 2;
                }
            }
        }
    };
    let ppm = match std::fs::read(&frame_path) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("pengux shot: cannot read {}: {e}", frame_path.display());
            return 1;
        }
    };
    match png::ppm_to_png(&ppm) {
        Ok(png_bytes) => {
            if let Some(parent) = Path::new(&out).parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Err(e) = std::fs::write(&out, &png_bytes) {
                eprintln!("pengux shot: cannot write {out}: {e}");
                return 1;
            }
            let dims = png::png_info(&png_bytes).unwrap_or((0, 0));
            println!(
                "{} -> {} ({}x{}, {} bytes, from {})",
                frame_path.display(),
                out,
                dims.0,
                dims.1,
                png_bytes.len(),
                frame_path.file_name().and_then(|s| s.to_str()).unwrap_or("?")
            );
            0
        }
        Err(e) => {
            eprintln!("pengux shot: {e}");
            1
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let Some(cmd) = args.get(1).map(String::as_str) else {
        help();
        std::process::exit(2);
    };
    let code = match cmd {
        "triage" => run_triage(&args[2..]),
        "device" => device::run(&args[2..]),
        "cmd" => cmd::run(&args[2..]),
        "shot" | "screenshot" => run_shot(&args[2..]),
        "mcp" => mcp::run(&args[2..]),
        "-V" | "--version" => {
            println!("pengux {}", env!("CARGO_PKG_VERSION"));
            0
        }
        "-h" | "--help" | "help" => {
            help();
            0
        }
        other => {
            eprintln!("pengux: unknown command {other:?}");
            help();
            2
        }
    };
    std::process::exit(code);
}
