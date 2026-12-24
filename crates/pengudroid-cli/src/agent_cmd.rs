//! Live agent command channel for the hosted app.
//!
//! The original synthetic-input hooks (`PENGUDROID_SYNTH_CLICK`,
//! `PENGUDROID_CLICK_TEXT`, `PENGUDROID_SYNTH_KEYS`) only run once, before the
//! input pump enters its live loop, and need a fresh app launch per action.
//! That is fine for a one-shot regression script, but an AI agent driving an
//! app needs to tap, type and inspect the view tree *after* seeing a frame.
//!
//! When `PENGUDROID_AGENT_CMD` names a file, the input pump tails it for
//! newline-delimited commands. Every command is parsed and expanded here into
//! timed touch/key operations, so the synchronous parser is unit-testable
//! without a guest.
//!
//! Wire format (one command per line; optional correlation id):
//!
//! ```text
//! c42|tap 360 673
//! c43|longpress 360 673 800
//! c44|swipe 360 1000 360 400 300
//! c45|key 28
//! c46|text hello world
//! c47|click_text Start server
//! c48|probe verbose
//! c49|back
//! c50|ping
//! ```
//!
//! Acknowledgements are appended to `PENGUDROID_AGENT_OUT` (default:
//! `<command-file>.out`) as `ack <id> ok <detail>` or
//! `ack <id> error <message>`.

use std::fmt;

/// One low-level operation emitted by the pump.
#[derive(Debug, Clone, PartialEq)]
pub enum Op {
    /// Absolute-time delay before the next queued operation runs.
    Wait { ms: u64 },
    TouchDown { x: f32, y: f32 },
    TouchMove { x: f32, y: f32 },
    TouchUp { x: f32, y: f32 },
    /// Linux evdev keycode, not Android keycode.
    Key { code: u32, pressed: bool },
    /// Commit Unicode text through the focused editor's `InputConnection`
    /// (falls back to US-layout key events for ASCII-only text when the
    /// focused view has no InputConnection).
    Text { id: Option<String>, text: String },
    /// Resolve a visible widget by text and tap its centre.
    ClickText { id: Option<String>, needle: String },
    /// Dump the current view tree to stdout.
    Probe { id: Option<String>, verbose: bool },
    /// Emit the completion acknowledgement for a command.
    Done { id: Option<String>, label: String },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Command {
    pub id: Option<String>,
    pub ops: Vec<Op>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError(pub String);

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

fn err<T>(msg: impl Into<String>) -> Result<T, ParseError> {
    Err(ParseError(msg.into()))
}

fn parse_f32(s: &str, what: &str) -> Result<f32, ParseError> {
    s.parse::<f32>()
        .ok()
        .filter(|v| v.is_finite())
        .ok_or_else(|| ParseError(format!("invalid {what}: {s:?}")))
}

fn parse_u64(s: &str, what: &str) -> Result<u64, ParseError> {
    s.parse::<u64>()
        .map_err(|_| ParseError(format!("invalid {what}: {s:?}")))
}

fn parse_keycode(s: &str) -> Result<u32, ParseError> {
    s.parse::<u32>()
        .ok()
        .filter(|v| *v <= 0x2ff)
        .ok_or_else(|| ParseError(format!("invalid Linux keycode: {s:?}")))
}

/// Map one ASCII character to `(Linux keycode, needs_shift)`.
///
/// Matches the physical US table in `keyboard.rs`, which is what the guest's
/// `KeyCharacterMap` uses when no desktop keymap is present.
pub fn char_to_key(c: char) -> Option<(u32, bool)> {
    let key = match c {
        'a'..='z' => Some((30 + (c as u32 - 'a' as u32), false)),
        'A'..='Z' => Some((30 + (c as u32 - 'A' as u32), true)),
        '1' => Some((2, false)),
        '2' => Some((3, false)),
        '3' => Some((4, false)),
        '4' => Some((5, false)),
        '5' => Some((6, false)),
        '6' => Some((7, false)),
        '7' => Some((8, false)),
        '8' => Some((9, false)),
        '9' => Some((10, false)),
        '0' => Some((11, false)),
        '-' => Some((12, false)),
        '_' => Some((12, true)),
        '=' => Some((13, false)),
        '+' => Some((13, true)),
        '[' => Some((26, false)),
        '{' => Some((26, true)),
        ']' => Some((27, false)),
        '}' => Some((27, true)),
        ';' => Some((39, false)),
        ':' => Some((39, true)),
        '\'' => Some((40, false)),
        '"' => Some((40, true)),
        '`' => Some((41, false)),
        '~' => Some((41, true)),
        '\\' => Some((43, false)),
        '|' => Some((43, true)),
        ',' => Some((51, false)),
        '<' => Some((51, true)),
        '.' => Some((52, false)),
        '>' => Some((52, true)),
        '/' => Some((53, false)),
        '?' => Some((53, true)),
        '!' => Some((2, true)),
        '@' => Some((3, true)),
        '#' => Some((4, true)),
        '$' => Some((5, true)),
        '%' => Some((6, true)),
        '^' => Some((7, true)),
        '&' => Some((8, true)),
        '*' => Some((9, true)),
        '(' => Some((10, true)),
        ')' => Some((11, true)),
        ' ' => Some((57, false)),
        '\t' => Some((15, false)),
        '\n' => Some((28, false)),
        _ => None,
    };
    key
}

const KEY_LEFTSHIFT: u32 = 42;

/// Expand printable ASCII text into timed physical key operations (US layout).
/// Returns `None` if any character has no US-layout mapping.
pub fn ascii_text_ops(text: &str) -> Option<Vec<Op>> {
    let mut ops = Vec::new();
    for ch in text.chars() {
        let (code, shift) = char_to_key(ch)?;
        if shift {
            ops.push(Op::Key { code: KEY_LEFTSHIFT, pressed: true });
            ops.push(Op::Wait { ms: 8 });
        }
        ops.push(Op::Key { code, pressed: true });
        ops.push(Op::Wait { ms: 12 });
        ops.push(Op::Key { code, pressed: false });
        if shift {
            ops.push(Op::Wait { ms: 8 });
            ops.push(Op::Key { code: KEY_LEFTSHIFT, pressed: false });
        }
        ops.push(Op::Wait { ms: 18 });
    }
    Some(ops)
}

/// Expand a line into timed operations. `id` is optional; callers can pass a
/// correlation id by prefixing the line with `id|command`.
pub fn parse_line(line: &str) -> Result<Command, ParseError> {
    let line = line.trim();
    if line.is_empty() {
        return err("empty command");
    }
    let (id, body) = match line.split_once('|') {
        Some((prefix, rest))
            if !prefix.is_empty() && !prefix.chars().any(char::is_whitespace) =>
        {
            (Some(prefix.to_string()), rest.trim())
        }
        _ => (None, line),
    };
    if body.is_empty() {
        return err("missing command after id");
    }
    let mut words = body.split_whitespace();
    let verb = words.next().unwrap_or("");
    let ops: Vec<Op> = match verb {
        "tap" => {
            let x = parse_f32(words.next().unwrap_or(""), "x")?;
            let y = parse_f32(words.next().unwrap_or(""), "y")?;
            if words.next().is_some() {
                return err("tap takes exactly two coordinates");
            }
            vec![
                Op::TouchDown { x, y },
                Op::Wait { ms: 80 },
                Op::TouchUp { x, y },
            ]
        }
        "longpress" => {
            let x = parse_f32(words.next().unwrap_or(""), "x")?;
            let y = parse_f32(words.next().unwrap_or(""), "y")?;
            let ms = match words.next() {
                Some(v) => parse_u64(v, "duration")?,
                None => 600,
            };
            if words.next().is_some() {
                return err("longpress takes x y [ms]");
            }
            vec![
                Op::TouchDown { x, y },
                Op::Wait { ms },
                Op::TouchUp { x, y },
            ]
        }
        "swipe" => {
            let x1 = parse_f32(words.next().unwrap_or(""), "x1")?;
            let y1 = parse_f32(words.next().unwrap_or(""), "y1")?;
            let x2 = parse_f32(words.next().unwrap_or(""), "x2")?;
            let y2 = parse_f32(words.next().unwrap_or(""), "y2")?;
            let ms = match words.next() {
                Some(v) => parse_u64(v, "duration")?,
                None => 300,
            };
            if words.next().is_some() {
                return err("swipe takes x1 y1 x2 y2 [ms]");
            }
            let steps = 8u64;
            let step_ms = (ms / steps).max(1);
            let mut ops = Vec::with_capacity(steps as usize * 2 + 3);
            ops.push(Op::TouchDown { x: x1, y: y1 });
            for step in 1..=steps {
                let t = step as f32 / steps as f32;
                ops.push(Op::Wait { ms: step_ms });
                ops.push(Op::TouchMove {
                    x: x1 + (x2 - x1) * t,
                    y: y1 + (y2 - y1) * t,
                });
            }
            ops.push(Op::Wait { ms: 20 });
            ops.push(Op::TouchUp { x: x2, y: y2 });
            ops
        }
        "key" => {
            let code = parse_keycode(words.next().unwrap_or(""))?;
            let state = words.next();
            if words.next().is_some() {
                return err("key takes <linux-keycode> [down|up]");
            }
            match state {
                None => vec![
                    Op::Key { code, pressed: true },
                    Op::Wait { ms: 30 },
                    Op::Key { code, pressed: false },
                ],
                Some("down") => vec![Op::Key { code, pressed: true }],
                Some("up") => vec![Op::Key { code, pressed: false }],
                Some(other) => return err(format!("unknown key state: {other:?}")),
            }
        }
        "text" => {
            // Preserve the text after the verb (spaces matter). The pump first
            // commits through the focused editor's InputConnection, which
            // handles arbitrary Unicode (Persian, emoji) and bypasses IME
            // remapping; ASCII text falls back to physical key events if the
            // view has no InputConnection.
            let text = body
                .strip_prefix("text")
                .map(str::trim_start)
                .unwrap_or("");
            if text.is_empty() {
                return err("text needs at least one character");
            }
            vec![Op::Text { id: id.clone(), text: text.to_string() }]
        }
        "click_text" => {
            let needle = body
                .strip_prefix("click_text")
                .map(str::trim)
                .unwrap_or("");
            if needle.is_empty() {
                return err("click_text needs a label");
            }
            vec![Op::ClickText { id: id.clone(), needle: needle.to_string() }]
        }
        "probe" => {
            let verbose = match words.next() {
                None => false,
                Some("verbose") | Some("-v") | Some("--verbose") => true,
                Some(other) => return err(format!("unknown probe argument: {other:?}")),
            };
            vec![Op::Probe { id: id.clone(), verbose }]
        }
        "back" => vec![
            Op::Key { code: 158, pressed: true },
            Op::Wait { ms: 30 },
            Op::Key { code: 158, pressed: false },
        ],
        "ping" => vec![Op::Done { id: id.clone(), label: "pong".into() }],
        other => return err(format!("unknown command: {other:?}")),
    };
    let mut ops = ops;
    // ClickText/Probe emit their own richer acknowledgement; everything else
    // gets a terminal Done op.
    let self_acking = matches!(
        ops.last(),
        Some(Op::ClickText { .. } | Op::Text { .. } | Op::Probe { .. } | Op::Done { .. })
    );
    if !self_acking && id.is_some() {
        ops.push(Op::Done { id: id.clone(), label: verb.to_string() });
    }
    Ok(Command { id, ops })
}

/// Parse every complete line in `text`.
pub fn parse_lines(text: &str) -> Vec<Result<Command, ParseError>> {
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(parse_line)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_tap_with_id_and_timing() {
        let cmd = parse_line("c42|tap 360.5 673").unwrap();
        assert_eq!(cmd.id.as_deref(), Some("c42"));
        assert_eq!(
            cmd.ops,
            vec![
                Op::TouchDown { x: 360.5, y: 673.0 },
                Op::Wait { ms: 80 },
                Op::TouchUp { x: 360.5, y: 673.0 },
                Op::Done { id: Some("c42".into()), label: "tap".into() },
            ]
        );
    }

    #[test]
    fn swipe_interpolates_and_ends_at_destination() {
        let cmd = parse_line("s1|swipe 0 0 80 40 16").unwrap();
        assert_eq!(cmd.ops.first(), Some(&Op::TouchDown { x: 0.0, y: 0.0 }));
        assert_eq!(cmd.ops[cmd.ops.len() - 1], Op::Done { id: Some("s1".into()), label: "swipe".into() });
        let before_up = &cmd.ops[cmd.ops.len() - 2];
        assert_eq!(before_up, &Op::TouchUp { x: 80.0, y: 40.0 });
        assert!(cmd.ops.iter().any(|op| *op == Op::TouchMove { x: 40.0, y: 20.0 }));
    }

    #[test]
    fn text_keeps_unicode_and_spaces_for_input_connection() {
        let cmd = parse_line("t7|text سلام دنیا 123").unwrap();
        assert_eq!(
            cmd.ops,
            vec![Op::Text { id: Some("t7".into()), text: "سلام دنیا 123".into() }]
        );
        let cmd = parse_line("text hello world").unwrap();
        assert_eq!(cmd.ops, vec![Op::Text { id: None, text: "hello world".into() }]);
    }

    #[test]
    fn ascii_fallback_uses_shift_for_uppercase_and_symbols() {
        let ops = ascii_text_ops("Hi!").unwrap();
        let keys: Vec<_> = ops
            .iter()
            .filter_map(|op| match op {
                Op::Key { code, pressed: true } => Some(*code),
                _ => None,
            })
            .collect();
        // US-physical key table (the guest's KeyCharacterMap without a desktop
        // keymap): Shift + 'H' = key 37, 'i' = 38, Shift + '1' = 2.
        assert_eq!(keys, vec![42, 37, 38, 42, 2]);
        assert!(ascii_text_ops("سلام").is_none());
    }

    #[test]
    fn click_text_preserves_spaces_and_self_acks() {
        let cmd = parse_line("a1|click_text Start server").unwrap();
        assert_eq!(
            cmd.ops,
            vec![Op::ClickText { id: Some("a1".into()), needle: "Start server".into() }]
        );
    }

    #[test]
    fn click_text_label_containing_pipe_has_no_id() {
        let cmd = parse_line("click_text a|b").unwrap();
        assert_eq!(cmd.id, None);
        assert_eq!(
            cmd.ops,
            vec![Op::ClickText { id: None, needle: "a|b".into() }]
        );
    }

    #[test]
    fn rejects_bad_input_without_panicking() {
        for bad in ["", "tap 1", "tap 1 2 3", "tap NaN 4", "swipe 1 2 3", "key 9999", "text", "nope", "probe loud"] {
            assert!(parse_line(bad).is_err(), "should reject {bad:?}");
        }
    }

    #[test]
    fn back_maps_escape_key_to_linux_back() {
        let cmd = parse_line("back").unwrap();
        assert_eq!(cmd.ops[0], Op::Key { code: 158, pressed: true });
        assert_eq!(cmd.ops[2], Op::Key { code: 158, pressed: false });
    }
}
