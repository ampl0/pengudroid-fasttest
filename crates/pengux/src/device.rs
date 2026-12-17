//! Virtual device profile shared with the daemon's telephony stub.
//!
//! The daemon re-reads [`pengudroid_proto::device_profile_path`] on every
//! `ITelephony` transaction, so changing the profile here takes effect live —
//! even while an app is already running. The format is a tiny `key = value`
//! text file that both this module and `pengudroid-daemon/src/stubs.rs` parse.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceProfile {
    pub radio_on: bool,
    pub call_state: String,
    pub data_activity: String,
    pub data_state: String,
    pub phone_type: String,
    pub network_type: String,
    pub has_icc: bool,
    pub device_id: String,
    pub imei: String,
    pub meid: String,
    // Virtual sensors (native NDK/SDL apps read these through ASensorManager*).
    // Values are raw strings kept in the same key=value format the shim parses:
    // "x,y,z" for axis sensors, a single float for scalar ones, and a motion
    // preset name for ambient animated drift.
    pub accelerometer: String,
    pub gyroscope: String,
    pub magnetometer: String,
    pub gravity: String,
    pub linear_acceleration: String,
    pub rotation_vector: String,
    pub light: String,
    pub proximity: String,
    pub pressure: String,
    pub humidity: String,
    pub temperature: String,
    pub motion: String,
}

impl Default for DeviceProfile {
    fn default() -> Self {
        DeviceProfile {
            radio_on: false,
            call_state: "idle".into(),
            data_activity: "none".into(),
            data_state: "disconnected".into(),
            phone_type: "gsm".into(),
            network_type: "unknown".into(),
            has_icc: false,
            device_id: String::new(),
            imei: String::new(),
            meid: String::new(),
            accelerometer: "0,0,9.8".into(),
            gyroscope: "0,0,0".into(),
            magnetometer: "50,-10,20".into(),
            gravity: "0,0,9.8".into(),
            linear_acceleration: "0,0,0".into(),
            rotation_vector: "0,0,0".into(),
            light: "120".into(),
            proximity: "-1".into(),
            pressure: "1013.25".into(),
            humidity: "45".into(),
            temperature: "25".into(),
            motion: "idle".into(),
        }
    }
}

fn parse_bool(s: &str) -> Option<bool> {
    match s.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" | "enabled" => Some(true),
        "0" | "false" | "no" | "off" | "disabled" => Some(false),
        _ => None,
    }
}

fn parse_vec3(s: &str) -> Option<[f32; 3]> {
    let mut parts = s.splitn(3, ',');
    let a = parts.next()?.trim().parse().ok()?;
    let b = parts.next()?.trim().parse().ok()?;
    let c = parts.next()?.trim().parse().ok()?;
    Some([a, b, c])
}

fn call_name(v: &str) -> String {
    match v.trim().to_ascii_lowercase().as_str() {
        "0" | "idle" => "idle".into(),
        "1" | "ringing" => "ringing".into(),
        "2" | "offhook" | "active" | "in_call" => "offhook".into(),
        other => other.to_string(),
    }
}

fn data_state_name(v: &str) -> String {
    match v.trim().to_ascii_lowercase().as_str() {
        "0" | "disconnected" => "disconnected".into(),
        "1" | "connecting" => "connecting".into(),
        "2" | "connected" => "connected".into(),
        "3" | "suspended" => "suspended".into(),
        other => other.to_string(),
    }
}

fn data_activity_name(v: &str) -> String {
    match v.trim().to_ascii_lowercase().as_str() {
        "0" | "none" => "none".into(),
        "1" | "in" => "in".into(),
        "2" | "out" => "out".into(),
        "3" | "inout" | "both" => "inout".into(),
        "4" | "dormant" => "dormant".into(),
        other => other.to_string(),
    }
}

fn phone_type_name(v: &str) -> String {
    match v.trim().to_ascii_lowercase().as_str() {
        "0" | "none" => "none".into(),
        "1" | "gsm" => "gsm".into(),
        "2" | "cdma" => "cdma".into(),
        "3" | "sip" => "sip".into(),
        other => other.to_string(),
    }
}

fn network_name(v: &str) -> String {
    match v.trim().to_ascii_lowercase().as_str() {
        "0" | "unknown" => "unknown".into(),
        "1" | "gprs" => "gprs".into(),
        "2" | "edge" => "edge".into(),
        "3" | "umts" => "umts".into(),
        "8" | "hsdpa" => "hsdpa".into(),
        "9" | "hsupa" => "hsupa".into(),
        "10" | "hspa" => "hspa".into(),
        "13" | "lte" => "lte".into(),
        "20" | "nr" | "5g" => "nr".into(),
        other => other.to_string(),
    }
}

impl DeviceProfile {
    pub fn load_from(path: &Path) -> DeviceProfile {
        std::fs::read_to_string(path)
            .map(|s| DeviceProfile::parse(&s))
            .unwrap_or_default()
    }

    pub fn load() -> DeviceProfile {
        DeviceProfile::load_from(&pengudroid_proto::device_profile_path())
    }

    pub fn parse(text: &str) -> DeviceProfile {
        let mut p = DeviceProfile::default();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else { continue };
            let key = key.trim().to_ascii_lowercase().replace('-', "_");
            let value = value.trim().trim_matches('"');
            match key.as_str() {
                "radio_on" | "radio" => {
                    if let Some(v) = parse_bool(value) {
                        p.radio_on = v;
                    }
                }
                "call_state" | "call" => p.call_state = call_name(value),
                "data_activity" => p.data_activity = data_activity_name(value),
                "data_state" => p.data_state = data_state_name(value),
                "phone_type" => p.phone_type = phone_type_name(value),
                "network_type" | "network" => p.network_type = network_name(value),
                "has_icc" | "sim" => {
                    if let Some(v) = parse_bool(value) {
                        p.has_icc = v;
                    }
                }
                "device_id" => p.device_id = value.to_string(),
                "imei" => p.imei = value.to_string(),
                "meid" => p.meid = value.to_string(),
                // Virtual sensor values (kept as raw text for the shim).
                "accelerometer" | "accel" => p.accelerometer = value.to_string(),
                "gyroscope" | "gyro" => p.gyroscope = value.to_string(),
                "magnetometer" | "mag" | "magnetic_field" => p.magnetometer = value.to_string(),
                "gravity" => p.gravity = value.to_string(),
                "linear_acceleration" | "linear" => p.linear_acceleration = value.to_string(),
                "rotation_vector" | "rotation" => p.rotation_vector = value.to_string(),
                "light" | "lux" => p.light = value.to_string(),
                "proximity" => p.proximity = value.to_string(),
                "pressure" => p.pressure = value.to_string(),
                "humidity" => p.humidity = value.to_string(),
                "temperature" | "ambient_temperature" => p.temperature = value.to_string(),
                "motion" => {
                    match value.trim().to_ascii_lowercase().as_str() {
                        "none" | "idle" | "drive" | "shake" => p.motion = value.trim().to_ascii_lowercase(),
                        other => p.motion = other.to_string(),
                    }
                }
                _ => {}
            }
        }
        p
    }

    pub fn render(&self) -> String {
        let mut out = String::new();
        out.push_str("# PenguDroid virtual device profile (read live by the daemon telephony stub)\n");
        out.push_str(&format!("radio_on = {}\n", self.radio_on));
        out.push_str(&format!("call_state = {}\n", self.call_state));
        out.push_str(&format!("data_activity = {}\n", self.data_activity));
        out.push_str(&format!("data_state = {}\n", self.data_state));
        out.push_str(&format!("phone_type = {}\n", self.phone_type));
        out.push_str(&format!("network_type = {}\n", self.network_type));
        out.push_str(&format!("has_icc = {}\n", self.has_icc));
        out.push_str(&format!("device_id = {}\n", self.device_id));
        out.push_str(&format!("imei = {}\n", self.imei));
        out.push_str(&format!("meid = {}\n", self.meid));
        out.push_str("# Virtual sensors (native NDK/SDL apps read these live)\n");
        out.push_str(&format!("motion = {}\n", self.motion));
        out.push_str(&format!("accelerometer = {}\n", self.accelerometer));
        out.push_str(&format!("gyroscope = {}\n", self.gyroscope));
        out.push_str(&format!("magnetometer = {}\n", self.magnetometer));
        out.push_str(&format!("gravity = {}\n", self.gravity));
        out.push_str(&format!("linear_acceleration = {}\n", self.linear_acceleration));
        out.push_str(&format!("rotation_vector = {}\n", self.rotation_vector));
        out.push_str(&format!("light = {}\n", self.light));
        out.push_str(&format!("proximity = {}\n", self.proximity));
        out.push_str(&format!("pressure = {}\n", self.pressure));
        out.push_str(&format!("humidity = {}\n", self.humidity));
        out.push_str(&format!("temperature = {}\n", self.temperature));
        out
    }

    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
        }
        // Write via a temporary file in the same directory so a reader never
        // observes a half-written profile (the daemon reads it per call).
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, self.render()).map_err(|e| format!("cannot write {}: {e}", tmp.display()))?;
        std::fs::rename(&tmp, path).map_err(|e| format!("cannot replace {}: {e}", path.display()))?;
        Ok(())
    }

    pub fn save(&self) -> Result<(), String> {
        self.save_to(&pengudroid_proto::device_profile_path())
    }

    pub fn to_json(&self) -> Value {
        json!({
            "radio_on": self.radio_on,
            "call_state": self.call_state,
            "data_activity": self.data_activity,
            "data_state": self.data_state,
            "phone_type": self.phone_type,
            "network_type": self.network_type,
            "has_icc": self.has_icc,
            "device_id": self.device_id,
            "imei": self.imei,
            "meid": self.meid,
            "accelerometer": self.accelerometer,
            "gyroscope": self.gyroscope,
            "magnetometer": self.magnetometer,
            "gravity": self.gravity,
            "linear_acceleration": self.linear_acceleration,
            "rotation_vector": self.rotation_vector,
            "light": self.light,
            "proximity": self.proximity,
            "pressure": self.pressure,
            "humidity": self.humidity,
            "temperature": self.temperature,
            "motion": self.motion,
        })
    }

    /// Apply one JSON-style key/value update; used by CLI flags and MCP.
    pub fn apply(&mut self, key: &str, value: &str) -> Result<(), String> {
        match key {
            "radio" | "radio_on" => {
                self.radio_on = parse_bool(value).ok_or_else(|| format!("invalid radio value: {value}"))?;
            }
            "call" | "call_state" => self.call_state = call_name(value),
            "data" | "data_state" => self.data_state = data_state_name(value),
            "data_activity" => self.data_activity = data_activity_name(value),
            "phone_type" => self.phone_type = phone_type_name(value),
            "network" | "network_type" => self.network_type = network_name(value),
            "sim" | "has_icc" => {
                self.has_icc = parse_bool(value).ok_or_else(|| format!("invalid sim value: {value}"))?;
            }
            "device_id" => self.device_id = value.trim_matches('"').to_string(),
            "imei" => self.imei = value.trim_matches('"').to_string(),
            "meid" => self.meid = value.trim_matches('"').to_string(),
            // Virtual sensors. Axis sensors expect "x,y,z"; scalars a number;
            // motion is a preset name. Passed through verbatim to the shim.
            "accelerometer" | "accel" => {
                let v = value.trim_matches('"');
                if !v.is_empty() && parse_vec3(v).is_none() {
                    return Err(format!("invalid accel value: {value} (want x,y,z)"));
                }
                self.accelerometer = v.to_string();
            }
            "gyroscope" | "gyro" => self.gyroscope = value.trim_matches('"').to_string(),
            "magnetometer" | "mag" | "magnetic_field" => self.magnetometer = value.trim_matches('"').to_string(),
            "gravity" => self.gravity = value.trim_matches('"').to_string(),
            "linear_acceleration" | "linear" => self.linear_acceleration = value.trim_matches('"').to_string(),
            "rotation_vector" | "rotation" => self.rotation_vector = value.trim_matches('"').to_string(),
            "light" | "lux" => self.light = value.trim_matches('"').to_string(),
            "proximity" => self.proximity = value.trim_matches('"').to_string(),
            "pressure" => self.pressure = value.trim_matches('"').to_string(),
            "humidity" => self.humidity = value.trim_matches('"').to_string(),
            "temperature" | "ambient_temperature" => self.temperature = value.trim_matches('"').to_string(),
            "motion" => {
                match value.trim().to_ascii_lowercase().as_str() {
                    "none" | "idle" | "drive" | "shake" => self.motion = value.trim().to_ascii_lowercase(),
                    other => return Err(format!("invalid motion value: {other} (none|idle|drive|shake)")),
                }
            }
            other => return Err(format!("unknown device field: {other}")),
        }
        Ok(())
    }

    pub fn apply_json(&mut self, obj: &serde_json::Map<String, Value>) -> Result<(), String> {
        for (k, v) in obj {
            let text = match v {
                Value::String(s) => s.clone(),
                Value::Bool(b) => b.to_string(),
                Value::Number(n) => n.to_string(),
                Value::Null => String::new(),
                other => return Err(format!("unsupported value for {k}: {other}")),
            };
            self.apply(k, &text)?;
        }
        Ok(())
    }
}

pub fn print_profile(path: &Path, json: bool) -> Result<(), String> {
    let p = if path.exists() {
        DeviceProfile::load_from(path)
    } else {
        DeviceProfile::default()
    };
    if json {
        println!("{}", serde_json::to_string_pretty(&p.to_json()).unwrap());
    } else {
        println!("profile  {}", path.display());
        print!("{}", p.render());
    }
    Ok(())
}

pub fn resolve_profile_path(arg: Option<&str>) -> PathBuf {
    arg.map(PathBuf::from).unwrap_or_else(pengudroid_proto::device_profile_path)
}

pub fn run(args: &[String]) -> i32 {
    let mut path_override: Option<String> = None;
    let mut rest: Vec<String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--file" | "--profile" => {
                i += 1;
                if i >= args.len() {
                    eprintln!("pengux device: --file needs a path");
                    return 2;
                }
                path_override = Some(args[i].clone());
            }
            other => rest.push(other.to_string()),
        }
        i += 1;
    }
    let path = resolve_profile_path(path_override.as_deref());
    let Some(sub) = rest.first().map(String::as_str) else {
        eprintln!("usage: pengux device [--file PATH] show [--json] | set [--reset] [--radio on|off] [--call idle|ringing|offhook] [--sim on|off] [--imei N] [--meid N] [--device-id N] [--network lte|nr|...] [--data connected|...] [--motion none|idle|drive|shake] [--accel x,y,z] [--gyro x,y,z] [--mag x,y,z] [--gravity x,y,z] [--linear x,y,z] [--rotation x,y,z] [--light lux] [--proximity cm] [--pressure hPa] [--humidity %] [--temperature C]");
        return 2;
    };
    match sub {
        "show" => {
            let json = rest.iter().any(|a| a == "--json");
            if let Err(e) = print_profile(&path, json) {
                eprintln!("pengux device: {e}");
                return 1;
            }
            0
        }
        "set" => {
            let mut profile = if path.exists() {
                DeviceProfile::load_from(&path)
            } else {
                DeviceProfile::default()
            };
            let mut json = false;
            let mut j = 1;
            let mut failed = None;
            while j < rest.len() {
                let flag = rest[j].as_str();
                match flag {
                    "--reset" => profile = DeviceProfile::default(),
                    "--json" => json = true,
                    "--radio" | "--call" | "--sim" | "--imei" | "--meid" | "--device-id" | "--network" | "--data" | "--data-activity" | "--phone-type"
                        | "--motion" | "--accel" | "--gyro" | "--mag" | "--magnetometer" | "--gravity" | "--linear" | "--rotation" | "--rotation-vector"
                        | "--light" | "--lux" | "--proximity" | "--pressure" | "--humidity" | "--temperature" => {
                        j += 1;
                        let Some(val) = rest.get(j) else {
                            eprintln!("pengux device: {flag} needs a value");
                            return 2;
                        };
                        let key = match flag {
                            "--device-id" => "device_id",
                            "--data-activity" => "data_activity",
                            "--phone-type" => "phone_type",
                            "--radio" => "radio",
                            "--call" => "call",
                            "--sim" => "sim",
                            "--imei" => "imei",
                            "--meid" => "meid",
                            "--network" => "network",
                            "--data" => "data",
                            "--motion" => "motion",
                            "--accel" => "accelerometer",
                            "--gyro" => "gyroscope",
                            "--mag" | "--magnetometer" => "magnetometer",
                            "--gravity" => "gravity",
                            "--linear" => "linear_acceleration",
                            "--rotation" | "--rotation-vector" => "rotation_vector",
                            "--light" | "--lux" => "light",
                            "--proximity" => "proximity",
                            "--pressure" => "pressure",
                            "--humidity" => "humidity",
                            "--temperature" => "temperature",
                            _ => unreachable!(),
                        };
                        if let Err(e) = profile.apply(key, val) {
                            failed = Some(e);
                            break;
                        }
                    }
                    other => {
                        failed = Some(format!("unknown set option: {other}"));
                        break;
                    }
                }
                j += 1;
            }
            if let Some(e) = failed {
                eprintln!("pengux device: {e}");
                return 2;
            }
            if let Err(e) = profile.save_to(&path) {
                eprintln!("pengux device: {e}");
                return 1;
            }
            if json {
                println!("{}", serde_json::to_string_pretty(&profile.to_json()).unwrap());
            } else {
                println!("wrote {}", path.display());
                print!("{}", profile.render());
            }
            0
        }
        other => {
            eprintln!("pengux device: unknown subcommand {other:?}");
            2
        }
    }
}

/// Shared socket directory helper for session files; mirrors the daemon.
pub fn runtime_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR").filter(|s| !s.is_empty()) {
        return PathBuf::from(dir).join("pengudroid");
    }
    // Same fallback as pengudroid-proto::default_socket_path().
    let uid = std::fs::metadata("/proc/self").ok().and_then(|m| {
        use std::os::unix::fs::MetadataExt;
        Some(m.uid())
    }).unwrap_or(0);
    PathBuf::from(format!("/tmp/pengudroid-{uid}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_renders_roundtrip() {
        let src = "radio_on = yes\ncall = ringing\nsim = on\nnetwork = lte\nimei = 350000000000001\n";
        let p = DeviceProfile::parse(src);
        assert!(p.radio_on && p.has_icc);
        assert_eq!(p.call_state, "ringing");
        assert_eq!(p.network_type, "lte");
        assert_eq!(p.imei, "350000000000001");
        let again = DeviceProfile::parse(&p.render());
        assert_eq!(p, again);
    }

    #[test]
    fn apply_json_updates_fields_and_rejects_unknown() {
        let mut p = DeviceProfile::default();
        let obj = serde_json::json!({"call": "offhook", "sim": true, "radio": true, "network": "nr", "imei": "123"});
        p.apply_json(obj.as_object().unwrap()).unwrap();
        assert_eq!(p.call_state, "offhook");
        assert!(p.has_icc && p.radio_on);
        assert_eq!(p.network_type, "nr");
        assert_eq!(p.imei, "123");
        assert!(p.apply_json(serde_json::json!({"bogus": 1}).as_object().unwrap()).is_err());
    }

    #[test]
    fn sensor_keys_roundtrip_and_apply() {
        let src = "motion = drive\naccelerometer = 1,2,3\ngyroscope = 0,0,0\nmagnetometer = 50,-10,20\nlight = 88\nproximity = 0.5\n";
        let p = DeviceProfile::parse(src);
        assert_eq!(p.motion, "drive");
        assert_eq!(p.accelerometer, "1,2,3");
        assert_eq!(p.gyroscope, "0,0,0");
        assert_eq!(p.magnetometer, "50,-10,20");
        assert_eq!(p.light, "88");
        assert_eq!(p.proximity, "0.5");
        // render -> parse roundtrip keeps them.
        let again = DeviceProfile::parse(&p.render());
        assert_eq!(p, again);

        let mut q = DeviceProfile::default();
        q.apply("accel", "7,8,9").unwrap();
        q.apply("gyro", "1,1,1").unwrap();
        q.apply("mag", "2,2,2").unwrap();
        q.apply("motion", "shake").unwrap();
        q.apply("light", "1200").unwrap();
        assert_eq!(q.accelerometer, "7,8,9");
        assert_eq!(q.gyroscope, "1,1,1");
        assert_eq!(q.magnetometer, "2,2,2");
        assert_eq!(q.motion, "shake");
        assert_eq!(q.light, "1200");
        assert!(q.apply("motion", "bogus").is_err());
        assert!(q.apply("accel", "not,a,vec").is_err());
    }
}
