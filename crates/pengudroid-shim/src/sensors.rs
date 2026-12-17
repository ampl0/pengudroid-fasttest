//! Virtual Android sensors for native (NDK / SDL) apps through the NDK
//! `ASensorManager_*` API.
//!
//! Before this module the shim returned an empty sensor list and a null
//! default sensor, so any native app that conditionally enabled a
//! tilt/step/temperature feature silently ran without it. These are real
//! virtual sensors instead:
//!
//! * `getDefaultSensor` returns a stable, non-null handle for every sensor in
//!   the small registry (accelerometer, gyroscope, magnetometer, gravity,
//!   linear acceleration, rotation vector, light, proximity, pressure,
//!   humidity, ambient temperature).
//! * `createEventQueue` / `enableSensor` / `getEvents` actually deliver
//!   events, using the caller's `ASensorEvent` stride (from `version`), which
//!   keeps this layout-agnostic across NDK header generations.
//! * Values are *live-mutable*: they come from the same `device.profile` the
//!   daemon and `pengux device` already share (`pengudroid_proto::device_profile_path`),
//!   re-read on every event batch, so an agent can pin or change a reading
//!   while a game is running:
//!
//! ```text
//! accelerometer = 0,0,9.8     # x,y,z (m/s^2)   ; gyroscope = 0,0,0 (rad/s)
//! magnetometer = 50,-10,20    # μT              ; light = 120 (lux)
//! proximity = -1              # cm, <0 = far    ; pressure = 1013.25 (hPa)
//! humidity = 45               # %               ; temperature = 25 (°C)
//! motion = idle               # none|idle|drive|shake
//! ```
//!
//! With `motion = idle` (the default) axes drift gently like a device resting
//! on a desk, so a game that reads sensors sees a live, moving stream without
//! any extra configuration. `PENGUDROID_TRACE_SENSOR=1` prints what was
//! delivered for debugging.

use std::sync::atomic::{AtomicU64, Ordering};

use libc::{c_char, c_int, c_void};

/// NDK `ASENSOR_TYPE_*` values (AOSP `sensors.h`).
const TYPE_ACCELEROMETER: c_int = 1;
const TYPE_MAGNETIC_FIELD: c_int = 2;
const TYPE_GYROSCOPE: c_int = 4;
const TYPE_LIGHT: c_int = 5;
const TYPE_PRESSURE: c_int = 6;
const TYPE_PROXIMITY: c_int = 8;
const TYPE_GRAVITY: c_int = 9;
const TYPE_LINEAR_ACCELERATION: c_int = 10;
const TYPE_ROTATION_VECTOR: c_int = 11;
const TYPE_RELATIVE_HUMIDITY: c_int = 12;
const TYPE_AMBIENT_TEMPERATURE: c_int = 13;

/// NDK `ASENSOR_REPORTING_MODE_CONTINUOUS`.
const MODE_CONTINUOUS: c_int = 0;

#[derive(Clone, Copy)]
#[repr(C)]
struct SensorDesc {
    stype: c_int,
    /// NUL-terminated C-string *addresses* (kept as `usize` so the static table
    /// stays `Sync`); the getters cast back to `*const c_char`. This is what
    /// `ASensor_getName`/`getVendor`/`getStringType` hand to C.
    name: usize,
    vendor: usize,
    string_type: usize,
    resolution: f32,
    max_range: f32,
    min_delay_us: c_int,
    fifo_max: c_int,
}

/// The registry of virtual sensors a native app can enumerate. The element
/// address is the sensor handle `getDefaultSensor`/`getSensorList` return, so
/// pointer identity is stable for the lifetime of the app. Built once at first
/// use (pointer→address casts are not const-eval'able, so no `static` table).
fn sensors() -> &'static [SensorDesc] {
    use std::sync::OnceLock;
    static S: OnceLock<Box<[SensorDesc]>> = OnceLock::new();
    S.get_or_init(|| {
        vec![
    SensorDesc { stype: TYPE_ACCELEROMETER, name: c"Pengu Accelerometer".as_ptr() as usize, vendor: c"PenguDroid".as_ptr() as usize, string_type: c"android.sensor.accelerometer".as_ptr() as usize, resolution: 0.01, max_range: 39.24, min_delay_us: 10_000, fifo_max: 500 },
    SensorDesc { stype: TYPE_MAGNETIC_FIELD, name: c"Pengu Magnetometer".as_ptr() as usize, vendor: c"PenguDroid".as_ptr() as usize, string_type: c"android.sensor.magnetic_field".as_ptr() as usize, resolution: 0.01, max_range: 2000.0, min_delay_us: 10_000, fifo_max: 500 },
    SensorDesc { stype: TYPE_GYROSCOPE, name: c"Pengu Gyroscope".as_ptr() as usize, vendor: c"PenguDroid".as_ptr() as usize, string_type: c"android.sensor.gyroscope".as_ptr() as usize, resolution: 0.001, max_range: 42.0, min_delay_us: 10_000, fifo_max: 500 },
    SensorDesc { stype: TYPE_LIGHT, name: c"Pengu Light".as_ptr() as usize, vendor: c"PenguDroid".as_ptr() as usize, string_type: c"android.sensor.light".as_ptr() as usize, resolution: 0.01, max_range: 100_000.0, min_delay_us: 20_000, fifo_max: 500 },
    SensorDesc { stype: TYPE_PRESSURE, name: c"Pengu Pressure".as_ptr() as usize, vendor: c"PenguDroid".as_ptr() as usize, string_type: c"android.sensor.pressure".as_ptr() as usize, resolution: 0.01, max_range: 1100.0, min_delay_us: 20_000, fifo_max: 500 },
    SensorDesc { stype: TYPE_PROXIMITY, name: c"Pengu Proximity".as_ptr() as usize, vendor: c"PenguDroid".as_ptr() as usize, string_type: c"android.sensor.proximity".as_ptr() as usize, resolution: 0.1, max_range: 10.0, min_delay_us: 20_000, fifo_max: 500 },
    SensorDesc { stype: TYPE_GRAVITY, name: c"Pengu Gravity".as_ptr() as usize, vendor: c"PenguDroid".as_ptr() as usize, string_type: c"android.sensor.gravity".as_ptr() as usize, resolution: 0.01, max_range: 39.24, min_delay_us: 10_000, fifo_max: 500 },
    SensorDesc { stype: TYPE_LINEAR_ACCELERATION, name: c"Pengu LinAccel".as_ptr() as usize, vendor: c"PenguDroid".as_ptr() as usize, string_type: c"android.sensor.linear_acceleration".as_ptr() as usize, resolution: 0.01, max_range: 39.24, min_delay_us: 10_000, fifo_max: 500 },
    SensorDesc { stype: TYPE_ROTATION_VECTOR, name: c"Pengu RotationVector".as_ptr() as usize, vendor: c"PenguDroid".as_ptr() as usize, string_type: c"android.sensor.rotation_vector".as_ptr() as usize, resolution: 0.00001, max_range: 1.0, min_delay_us: 10_000, fifo_max: 500 },
    SensorDesc { stype: TYPE_RELATIVE_HUMIDITY, name: c"Pengu Humidity".as_ptr() as usize, vendor: c"PenguDroid".as_ptr() as usize, string_type: c"android.sensor.relative_humidity".as_ptr() as usize, resolution: 0.1, max_range: 100.0, min_delay_us: 20_000, fifo_max: 500 },
    SensorDesc { stype: TYPE_AMBIENT_TEMPERATURE, name: c"Pengu Temperature".as_ptr() as usize, vendor: c"PenguDroid".as_ptr() as usize, string_type: c"android.sensor.ambient_temperature".as_ptr() as usize, resolution: 0.1, max_range: 80.0, min_delay_us: 20_000, fifo_max: 500 },
        ]
        .into_boxed_slice()
    })
}

fn sensor_name(d: &SensorDesc) -> *const c_char { d.name as *const c_char }
fn sensor_vendor(d: &SensorDesc) -> *const c_char { d.vendor as *const c_char }
fn sensor_string_type(d: &SensorDesc) -> *const c_char { d.string_type as *const c_char }

/// Stable manager handle: any non-null pointer with an address we own.
static MANAGER: u8 = 0;

fn manager_handle() -> *mut c_void {
    &MANAGER as *const u8 as *mut c_void
}

/// Resolve a sensor handle (an address inside [`sensors`]) back to its
/// descriptor, or `None` for any foreign pointer (e.g. null).
fn sensor_by_handle(handle: *const c_void) -> Option<&'static SensorDesc> {
    if handle.is_null() {
        return None;
    }
    let table = sensors();
    let base = table.as_ptr() as usize;
    let ptr = handle as usize;
    if ptr < base {
        return None;
    }
    let idx = (ptr - base) / std::mem::size_of::<SensorDesc>();
    table.get(idx)
}

/// Per-queue state. `enabled` holds the sensor *types* that were turned on;
/// the queue is owned by the app (boxed, freed by `destroyEventQueue`).
struct SensorQueue {
    enabled: Vec<c_int>,
    /// Set once the first non-empty `getEvents` has been traced, so the trace
    /// line proves delivery without flooding the log at game poll rates.
    traced: bool,
}

/// A tiny process-wide tick so animated readings are monotonic across queues.
static TICK: AtomicU64 = AtomicU64::new(0);

// ---------------------------------------------------------------------------
// Device-profile-backed sensor values
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Debug)]
enum Motion {
    None,
    Idle,
    Drive,
    Shake,
}

#[derive(Clone, Copy)]
struct SensorValues {
    accel: [f32; 3],
    gyro: [f32; 3],
    mag: [f32; 3],
    gravity: [f32; 3],
    linear: [f32; 3],
    rotation: [f32; 3],
    light: f32,
    proximity: f32,
    pressure: f32,
    humidity: f32,
    temperature: f32,
    motion: Motion,
}

impl Default for SensorValues {
    fn default() -> Self {
        SensorValues {
            accel: [0.0, 0.0, 9.8],
            gyro: [0.0, 0.0, 0.0],
            mag: [50.0, -10.0, 20.0],
            gravity: [0.0, 0.0, 9.8],
            linear: [0.0, 0.0, 0.0],
            rotation: [0.0, 0.0, 0.0],
            light: 120.0,
            proximity: -1.0,
            pressure: 1013.25,
            humidity: 45.0,
            temperature: 25.0,
            motion: Motion::Idle,
        }
    }
}

fn motion_of(s: &str) -> Motion {
    match s.trim().to_ascii_lowercase().as_str() {
        "none" | "off" | "static" => Motion::None,
        "drive" | "driving" => Motion::Drive,
        "shake" => Motion::Shake,
        _ => Motion::Idle,
    }
}

fn parse_vec3(s: &str) -> Option<[f32; 3]> {
    let mut parts = s.splitn(3, ',');
    let a = parts.next()?.trim().parse().ok()?;
    let b = parts.next()?.trim().parse().ok()?;
    let c = parts.next()?.trim().parse().ok()?;
    Some([a, b, c])
}

fn parse_f32(s: &str) -> Option<f32> {
    s.trim().parse().ok()
}

impl SensorValues {
    /// Re-read the shared device profile. Unknown or missing keys keep the
    /// defaults, so a stock profile still exposes a full, animated sensor set.
    fn load() -> SensorValues {
        let mut v = SensorValues::default();
        let Ok(text) = std::fs::read_to_string(pengudroid_proto::device_profile_path()) else {
            return v;
        };
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else { continue };
            let key = key.trim().to_ascii_lowercase().replace('-', "_");
            let value = value.trim().trim_matches('"');
            match key.as_str() {
                "motion" => v.motion = motion_of(value),
                "accelerometer" | "accel" => {
                    if let Some(x) = parse_vec3(value) { v.accel = x; }
                }
                "gyroscope" | "gyro" => {
                    if let Some(x) = parse_vec3(value) { v.gyro = x; }
                }
                "magnetometer" | "mag" | "magnetic_field" => {
                    if let Some(x) = parse_vec3(value) { v.mag = x; }
                }
                "gravity" => {
                    if let Some(x) = parse_vec3(value) { v.gravity = x; }
                }
                "linear_acceleration" | "linear" => {
                    if let Some(x) = parse_vec3(value) { v.linear = x; }
                }
                "rotation_vector" | "rotation" => {
                    if let Some(x) = parse_vec3(value) { v.rotation = x; }
                }
                "light" | "lux" => {
                    if let Some(x) = parse_f32(value) { v.light = x; }
                }
                "proximity" => {
                    if let Some(x) = parse_f32(value) { v.proximity = x; }
                }
                "pressure" => {
                    if let Some(x) = parse_f32(value) { v.pressure = x; }
                }
                "humidity" => {
                    if let Some(x) = parse_f32(value) { v.humidity = x; }
                }
                "temperature" | "ambient_temperature" => {
                    if let Some(x) = parse_f32(value) { v.temperature = x; }
                }
                _ => {}
            }
        }
        v
    }

    /// The base (unaanimated) reading for a sensor type: the union floats that
    /// go into `ASensorEvent.un` at offset 24. First component at [0].
    fn base_for(&self, stype: c_int) -> [f32; 4] {
        match stype {
            TYPE_ACCELEROMETER => [self.accel[0], self.accel[1], self.accel[2], 0.0],
            TYPE_GYROSCOPE => [self.gyro[0], self.gyro[1], self.gyro[2], 0.0],
            TYPE_MAGNETIC_FIELD => [self.mag[0], self.mag[1], self.mag[2], 0.0],
            TYPE_GRAVITY => [self.gravity[0], self.gravity[1], self.gravity[2], 0.0],
            TYPE_LINEAR_ACCELERATION => [self.linear[0], self.linear[1], self.linear[2], 0.0],
            TYPE_ROTATION_VECTOR => [self.rotation[0], self.rotation[1], self.rotation[2], 0.0],
            TYPE_LIGHT => [self.light, 0.0, 0.0, 0.0],
            TYPE_PROXIMITY => [self.proximity, 0.0, 0.0, 0.0],
            TYPE_PRESSURE => [self.pressure, 0.0, 0.0, 0.0],
            TYPE_RELATIVE_HUMIDITY => [self.humidity, 0.0, 0.0, 0.0],
            TYPE_AMBIENT_TEMPERATURE => [self.temperature, 0.0, 0.0, 0.0],
            _ => [0.0, 0.0, 0.0, 0.0],
        }
    }

    /// Amplitude of the ambient motion wobble. `Idle` is tiny desk tremor so a
    /// poller sees a live stream; `Drive`/`Shake` make motion unmistakable for
    /// games that tilt-to-steer or respond to jolts.
    fn wobble(&self) -> f32 {
        match self.motion {
            Motion::None => 0.0,
            Motion::Idle => 0.12,
            Motion::Drive => 0.6,
            Motion::Shake => 2.0,
        }
    }
}

fn now_nanos() -> i64 {
    let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut ts) };
    (ts.tv_sec as i64) * 1_000_000_000 + ts.tv_nsec as i64
}

/// Produce the event payload for one sensor type at tick `t`.
fn reading(stype: c_int, values: &SensorValues, t: i64) -> [f32; 4] {
    let mut base = values.base_for(stype);
    let amp = values.wobble();
    if amp > 0.0 {
        // Slow, mutually-orthogonal wobble: phase/frequency differ per axis.
        let s = t as f64 / 1.0e8_f64; // radians scale over time
        for j in 0..3 {
            let wobble = amp as f64 * (s * (0.7 + 0.31 * j as f64) + 1.7 * j as f64);
            base[j] += wobble as f32;
        }
    }
    base
}

// ---------------------------------------------------------------------------
// ASensorManager NDK entry points
// ---------------------------------------------------------------------------

#[no_mangle]
pub extern "C" fn ASensorManager_getInstance() -> *mut c_void {
    manager_handle()
}

#[no_mangle]
pub extern "C" fn ASensorManager_getInstanceForPackage(_package_name: *const c_char) -> *mut c_void {
    manager_handle()
}

#[no_mangle]
pub unsafe extern "C" fn ASensorManager_getSensorList(
    _manager: *mut c_void,
    list: *mut *const *mut c_void,
) -> c_int {
    if std::env::var_os("PENGUDROID_TRACE_SENSOR").is_some() {
        eprintln!("[sensor] getSensorList ptrs={} first={:p}", sensor_ptrs().len(), sensor_ptrs().as_ptr());
    }
    if !list.is_null() {
        *list = sensor_ptrs().as_ptr() as *const *mut c_void;
    }
    sensor_ptrs().len() as c_int
}

/// ASensorList is documented as an array of *sensor-handle pointers*
/// (`list[i]` is an `ASensor const*`): each element here is the stable address
/// of a [`SensorDesc`], matching how apps iterate enumeration results. Stored
/// as `usize` so the cache is `Send + Sync`.
fn sensor_ptrs() -> &'static [usize] {
    static PTRS: std::sync::OnceLock<Vec<usize>> = std::sync::OnceLock::new();
    PTRS.get_or_init(|| {
        sensors()
            .iter()
            .map(|d| (d as *const SensorDesc) as usize)
            .collect::<Vec<_>>()
    })
}

#[no_mangle]
pub extern "C" fn ASensorManager_getDefaultSensor(_manager: *mut c_void, sensor_type: c_int) -> *mut c_void {
    sensor_by_type(sensor_type).map_or(std::ptr::null_mut(), |d| {
        (d as *const SensorDesc) as *mut c_void
    })
}

#[no_mangle]
pub extern "C" fn ASensorManager_getDefaultSensorEx(
    _manager: *mut c_void,
    sensor_type: c_int,
    _wake_up: bool,
) -> *mut c_void {
    ASensorManager_getDefaultSensor(_manager, sensor_type)
}

fn sensor_by_type(stype: c_int) -> Option<&'static SensorDesc> {
    sensors().iter().find(|d| d.stype == stype)
}

#[no_mangle]
pub extern "C" fn ASensorManager_createEventQueue(
    _manager: *mut c_void,
    _looper: *mut c_void,
    _ident: c_int,
    _callback: *const c_void,
    _data: *mut c_void,
) -> *mut c_void {
    Box::into_raw(Box::new(SensorQueue { enabled: Vec::new(), traced: false })) as *mut c_void
}

#[no_mangle]
pub unsafe extern "C" fn ASensorManager_destroyEventQueue(_manager: *mut c_void, queue: *mut c_void) -> c_int {
    if !queue.is_null() {
        drop(Box::from_raw(queue as *mut SensorQueue));
    }
    0
}

// ASensor metadata ----------------------------------------------------------

#[no_mangle]
pub extern "C" fn ASensor_getName(sensor: *const c_void) -> *const c_char {
    sensor_by_handle(sensor).map_or(c"PenguSensor".as_ptr(), |d| sensor_name(d))
}

#[no_mangle]
pub extern "C" fn ASensor_getVendor(sensor: *const c_void) -> *const c_char {
    sensor_by_handle(sensor).map_or(c"PenguDroid".as_ptr(), |d| sensor_vendor(d))
}

#[no_mangle]
pub extern "C" fn ASensor_getStringType(sensor: *const c_void) -> *const c_char {
    sensor_by_handle(sensor).map_or(c"android.sensor.accelerometer".as_ptr(), |d| sensor_string_type(d))
}

#[no_mangle]
pub extern "C" fn ASensor_getType(sensor: *const c_void) -> c_int {
    sensor_by_handle(sensor).map_or(0, |d| d.stype)
}

#[no_mangle]
pub extern "C" fn ASensor_getMinDelay(sensor: *const c_void) -> c_int {
    sensor_by_handle(sensor).map_or(10000, |d| d.min_delay_us)
}

#[no_mangle]
pub extern "C" fn ASensor_getResolution(sensor: *const c_void) -> f32 {
    sensor_by_handle(sensor).map_or(0.01, |d| d.resolution)
}

#[no_mangle]
pub extern "C" fn ASensor_getMaxRange(sensor: *const c_void) -> f32 {
    sensor_by_handle(sensor).map_or(0.0, |d| d.max_range)
}

#[no_mangle]
pub extern "C" fn ASensor_getFifoMaxEventCount(sensor: *const c_void) -> c_int {
    sensor_by_handle(sensor).map_or(0, |d| d.fifo_max)
}

#[no_mangle]
pub extern "C" fn ASensor_getFifoReservedEventCount(_sensor: *const c_void) -> c_int {
    0
}

#[no_mangle]
pub extern "C" fn ASensor_getReportingMode(sensor: *const c_void) -> c_int {
    // Continuous only; there is no one-shot/wakeup sensor to misrepresent.
    let _ = sensor;
    MODE_CONTINUOUS
}

#[no_mangle]
pub extern "C" fn ASensor_isWakeUpSensor(_sensor: *const c_void) -> c_int {
    0
}

// ASensorEventQueue ---------------------------------------------------------

#[no_mangle]
pub unsafe extern "C" fn ASensorEventQueue_enableSensor(queue: *mut c_void, sensor: *const c_void) -> c_int {
    let Some(desc) = sensor_by_handle(sensor) else { return -1 };
    let q = queue as *mut SensorQueue;
    if q.is_null() {
        return -1;
    }
    let q = &mut *q;
    if !q.enabled.contains(&desc.stype) {
        q.enabled.push(desc.stype);
    }
    if std::env::var_os("PENGUDROID_TRACE_SENSOR").is_some() {
        eprintln!("[sensor] enabled type {} ({})", desc.stype, desc.string_type);
    }
    0
}

#[no_mangle]
pub unsafe extern "C" fn ASensorEventQueue_disableSensor(queue: *mut c_void, sensor: *const c_void) -> c_int {
    let Some(desc) = sensor_by_handle(sensor) else { return -1 };
    if queue.is_null() {
        return -1;
    }
    let q = &mut *(queue as *mut SensorQueue);
    q.enabled.retain(|t| *t != desc.stype);
    0
}

#[no_mangle]
pub unsafe extern "C" fn ASensorEventQueue_setEventRate(
    _queue: *mut c_void,
    _sensor: *const c_void,
    _usec: c_int,
) -> c_int {
    0
}

#[no_mangle]
pub unsafe extern "C" fn ASensorEventQueue_hasEvents(queue: *mut c_void) -> c_int {
    if queue.is_null() {
        return 0;
    }
    let q = &*(queue as *const SensorQueue);
    (!q.enabled.is_empty()) as c_int
}

/// Number of bytes per event. The caller sets `events[0].version` to its own
/// `sizeof(ASensorEvent)` before calling, which makes the whole buffer
/// layout-agnostic; 104 is the 64-bit NDK value used as a sane fallback.
fn event_stride(events: *mut c_void, count: usize) -> usize {
    if count == 0 || events.is_null() {
        return 104;
    }
    let version = unsafe { *(events as *const i32) };
    if (24..=256).contains(&version) {
        version as usize
    } else {
        104
    }
}

unsafe fn write_event(dst: *mut u8, stype: c_int, ts: i64, floats: [f32; 4]) {
    let sensor: i32 = stype; // handle id == type for the virtual registry
    std::ptr::write_unaligned(dst.add(4) as *mut i32, sensor);
    std::ptr::write_unaligned(dst.add(8) as *mut i32, stype);
    std::ptr::write_unaligned(dst.add(12) as *mut i32, 0);
    std::ptr::write_unaligned(dst.add(16) as *mut i64, ts);
    std::ptr::copy_nonoverlapping(floats.as_ptr(), dst.add(24).cast(), 4);
    // flags (offset 88) stay zero unless the caller wrote them; reserved1 (92)
    // is left alone. `version` (offset 0) is untouched: the caller owns it and
    // defined the stride we are honouring.
}

#[no_mangle]
pub unsafe extern "C" fn ASensorEventQueue_getEvents(
    queue: *mut c_void,
    events: *mut c_void,
    count: usize,
) -> isize {
    if queue.is_null() || events.is_null() || count == 0 {
        return 0;
    }
    let q = &mut *(queue as *mut SensorQueue);
    if q.enabled.is_empty() {
        return 0;
    }
    let stride = event_stride(events, count);
    let values = SensorValues::load();
    let ts = now_nanos();
    let tick = TICK.fetch_add(1, Ordering::Relaxed) as i64;
    let base = events as *mut u8;
    let n = q.enabled.len().min(count);
    for (i, &stype) in q.enabled.iter().take(n).enumerate() {
        let floats = reading(stype, &values, tick * 4_000_000 + ts);
        write_event(base.add(i * stride), stype, ts, floats);
    }
    if !q.traced && std::env::var_os("PENGUDROID_TRACE_SENSOR").is_some() {
        q.traced = true;
        if let Some(&stype) = q.enabled.first() {
            let f = reading(stype, &values, tick);
            println!("[sensor] getEvents delivered {} events, first type {} = ({:.4}, {:.4}, {:.4})",
                n, stype, f[0], f[1], f[2]);
        }
    }
    n as isize
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tests set the process-global `PENGUDROID_DEVICE_PROFILE` env var,
    /// which `SensorValues::load` reads; a static lock keeps the env-setting
    /// tests from racing each other on that shared state.
    static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn profile(pairs: &[(&str, &str)]) -> String {
        let mut out = String::new();
        for (k, v) in pairs {
            out.push_str(&format!("{k} = {v}\n"));
        }
        out
    }

    #[test]
    fn parses_sensor_keys_and_defaults() {
        let _guard = ENV_LOCK.lock().unwrap();
        let text = profile(&[("accelerometer", "1,2,3"), ("motion", "none"), ("light", "88"), ("proximity", "0.5")]);
        let dir = std::env::temp_dir().join(format!("pd-sensor-parse-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("device.profile");
        std::fs::write(&path, &text).unwrap();
        std::env::set_var("PENGUDROID_DEVICE_PROFILE", &path);
        let v = SensorValues::load();
        assert_eq!(v.accel, [1.0, 2.0, 3.0]);
        assert_eq!(v.motion, Motion::None);
        assert_eq!(v.light, 88.0_f32);
        assert_eq!(v.proximity, 0.5_f32);
        // untouched keys keep defaults
        assert_eq!(v.gyro, [0.0, 0.0, 0.0]);
        assert_eq!(v.gravity, [0.0, 0.0, 9.8]);
    }

    #[test]
    fn handles_and_types_resolve() {
        let accel = ASensorManager_getDefaultSensor(manager_handle(), TYPE_ACCELEROMETER);
        assert!(!accel.is_null());
        assert_eq!(ASensor_getType(accel), TYPE_ACCELEROMETER);
        assert_eq!(ASensorManager_getDefaultSensor(manager_handle(), 999), std::ptr::null_mut());
        // ASensorList is an array of *sensor-handle pointers*: `list[i]` is an
        // `ASensor const*`. Each element must resolve through ASensor_getType.
        let mut list: *const *const c_void = std::ptr::null();
        let n = unsafe {
            ASensorManager_getSensorList(manager_handle(), &mut list as *mut *const *const c_void as *mut *const *mut c_void)
        };
        assert!(n >= 10);
        let first = unsafe { *list };
        assert!(!list.is_null());
        assert_eq!(ASensor_getType(first as *const c_void), TYPE_ACCELEROMETER);
        // Enumeration yields distinct, resolvable handles for every sensor.
        for i in 0..n as usize {
            let h = unsafe { *list.add(i) };
            assert!(sensor_by_handle(h as *const c_void).is_some(), "handle {i} unresolved");
        }
    }

    #[test]
    fn queue_delivers_events_matching_live_profile() {
        let _guard = ENV_LOCK.lock().unwrap();
        let dir = std::env::temp_dir().join(format!("pd-sensor-q-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("device.profile");
        std::fs::write(&path, profile(&[("accelerometer", "1,2,3"), ("motion", "none")])).unwrap();
        std::env::set_var("PENGUDROID_DEVICE_PROFILE", &path);

        let mgr = manager_handle();
        let q = ASensorManager_createEventQueue(mgr, std::ptr::null_mut(), 0, std::ptr::null(), std::ptr::null_mut());
        assert!(!q.is_null());
        let accel = ASensorManager_getDefaultSensor(mgr, TYPE_ACCELEROMETER);
        assert_eq!(unsafe { ASensorEventQueue_enableSensor(q, accel) }, 0);
        assert_eq!(unsafe { ASensorEventQueue_hasEvents(q) }, 1);

        // Caller's events buffer, version = 104 (64-bit NDK stride).
        let mut buf = [0u8; 3 * 104];
        let version: i32 = 104;
        buf[..4].copy_from_slice(&version.to_ne_bytes());
        let n = unsafe { ASensorEventQueue_getEvents(q, buf.as_mut_ptr().cast(), 3) };
        assert_eq!(n, 1);
        // type at +8, timestamp +16, floats at +24
        let ty = i32::from_ne_bytes(buf[8..12].try_into().unwrap());
        assert_eq!(ty, TYPE_ACCELEROMETER);
        let ts = i64::from_ne_bytes(buf[16..24].try_into().unwrap());
        assert!(ts > 0);
        let x = f32::from_ne_bytes(buf[24..28].try_into().unwrap());
        let y = f32::from_ne_bytes(buf[28..32].try_into().unwrap());
        let z = f32::from_ne_bytes(buf[32..36].try_into().unwrap());
        assert!((x - 1.0).abs() < 1e-3 && (y - 2.0).abs() < 1e-3 && (z - 3.0).abs() < 1e-3);

        // Live mutation: change the profile on disk, next poll sees it.
        std::fs::write(&path, profile(&[("accelerometer", "7,8,9"), ("motion", "none")])).unwrap();
        let n2 = unsafe { ASensorEventQueue_getEvents(q, buf.as_mut_ptr().cast(), 3) };
        assert_eq!(n2, 1);
        let x = f32::from_ne_bytes(buf[24..28].try_into().unwrap());
        let y = f32::from_ne_bytes(buf[28..32].try_into().unwrap());
        eprintln!("live-mutation readback: x={x} y={y} buf[0..4]={:?}", &buf[..4]);
        assert!((x - 7.0).abs() < 1e-3 && (y - 8.0).abs() < 1e-3);

        unsafe { ASensorManager_destroyEventQueue(mgr, q) };
    }

    #[test]
    fn idle_motion_is_alive_but_small() {
        let v = SensorValues::default();
        let a = reading(TYPE_ACCELEROMETER, &v, 12345);
        let b = reading(TYPE_ACCELEROMETER, &v, 12346);
        assert!(a != b, "idle motion must animate");
        // Stays near a device-at-rest reading: |z - 9.8| small.
        assert!((a[2] - 9.8).abs() < 0.5, "idle z drift {:?}", a);
    }
}
