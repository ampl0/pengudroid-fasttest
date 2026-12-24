//! Paced silent sink: the guest falls back to this hidden command when the
//! host has neither pw-cat nor aplay. It must consume PCM at real time, not
//! drain the pipe instantly.

use std::io::Write;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn pengudroid() -> Command {
    Command::new(env!("CARGO_BIN_EXE_pengudroid"))
}

#[test]
fn null_sink_paces_pcm_at_the_stream_rate() {
    // 8000 Hz, mono, S16LE = 16000 bytes/s; 4000 bytes = 0.25 s.
    let mut child = pengudroid()
        .args(["__audio-null", "8000", "1"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn __audio-null");
    let start = Instant::now();
    child.stdin.take().unwrap().write_all(&vec![0u8; 4000]).unwrap();
    let status = child.wait().unwrap();
    let elapsed = start.elapsed();
    assert!(status.success(), "null sink exited with {status}");
    assert!(
        elapsed >= Duration::from_millis(220),
        "null sink drained 0.25 s of PCM in {elapsed:?}"
    );
    assert!(
        elapsed < Duration::from_secs(2),
        "null sink paced far too slowly: {elapsed:?}"
    );
}

#[test]
fn null_sink_rejects_invalid_stream_parameters() {
    for args in [vec!["__audio-null", "0", "1"], vec!["__audio-null", "48000", "0"]] {
        let status = pengudroid().args(args).status().unwrap();
        assert_eq!(status.code(), Some(2));
    }
}
