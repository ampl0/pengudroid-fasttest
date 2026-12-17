//! Stub implementations of the Android platform services.
//!
//! These exist so that guests which probe for `phone`, `media.camera`, or the
//! activity manager get a well-formed, honest answer instead of a hang.
//!
//! **Telephony is the exception.** `ITelephony` uses its real AIDL transaction
//! codes and marshals replies in the real `Parcel` format (see
//! [`crate::parcel`]), modelling a no-SIM, radio-off device. The remaining
//! services are still stubs: their transaction codes are illustrative and the
//! replies are minimal. Real implementations would marshal `Parcel` bytes to
//! match each AIDL method exactly.
//!
//! Marked clearly so nobody mistakes these for working camera/AMS/PMS.

use crate::parcel::ParcelWriter;
use crate::services::{Reply, ServiceKind};

/// The set of platform services PenguDroid advertises, as
/// `(name, interface, kind)`.
pub fn system_services() -> Vec<(&'static str, &'static str, ServiceKind)> {
    vec![
        ("activity", "android.app.IActivityManager", ServiceKind::ActivityManager),
        ("package", "android.content.pm.IPackageManager", ServiceKind::PackageManager),
        ("window", "android.view.IWindowManager", ServiceKind::WindowManager),
        ("SurfaceFlinger", "android.gui.ISurfaceComposer", ServiceKind::SurfaceComposer),
        ("media.camera", "android.hardware.ICameraService", ServiceKind::Camera),
        ("media.audio_flinger", "android.media.IAudioFlinger", ServiceKind::AudioFlinger),
        ("phone", "com.android.internal.telephony.ITelephony", ServiceKind::Telephony),
        ("input", "android.hardware.input.IInputFlinger", ServiceKind::InputFlinger),
    ]
}

/// Largest parcel we will echo back, to bound a hostile/buggy request loop.
const MAX_REPLY: usize = 4096;

/// Helper: an empty Parcel reply (the common "nothing to return" case).
fn empty_ok() -> Reply {
    Reply::ok(Vec::new())
}

fn i32_reply(v: i32) -> Reply {
    Reply::ok(v.to_le_bytes().to_vec())
}

// ---------------------------------------------------------------------------
// Telephony
// ---------------------------------------------------------------------------
//
// `ITelephony` is a real AIDL interface, so its transaction codes are not free
// choices: the AIDL compiler numbers methods in declaration order starting at
// `FIRST_CALL_TRANSACTION` (1). The constants below are that numbering for the
// subset of methods a normal app reaches through `TelephonyManager`, taken from
// `frameworks/base/telephony/java/com/android/internal/telephony/ITelephony.aidl`.
//
// The numbering is stable for a given AOSP release but can shift when methods
// are inserted, so each constant names its method and the replies are marshalled
// with the real `Parcel` format (see [`crate::parcel`]).
//
// The device modelled is a **no-SIM, radio-off** phone: every query answers the
// inert value a device without a SIM reports, which is what lets apps that probe
// telephony degrade gracefully instead of throwing.

/// `isRadioOn(String callingPackage)`.
pub const TELEPHONY_IS_RADIO_ON: u32 = 3;
/// `getCallState()`.
pub const TELEPHONY_GET_CALL_STATE: u32 = 34;
/// `getDataActivity()`.
pub const TELEPHONY_GET_DATA_ACTIVITY: u32 = 36;
/// `getDataState()`.
pub const TELEPHONY_GET_DATA_STATE: u32 = 38;
/// `getActivePhoneType()`.
pub const TELEPHONY_GET_ACTIVE_PHONE_TYPE: u32 = 40;
/// `getNetworkTypeForSubscriber(int, String, String)`.
pub const TELEPHONY_GET_NETWORK_TYPE: u32 = 64;
/// `getDataNetworkType(String, String)`.
pub const TELEPHONY_GET_DATA_NETWORK_TYPE: u32 = 65;
/// `getVoiceNetworkTypeForSubscriber(int, String, String)`.
pub const TELEPHONY_GET_VOICE_NETWORK_TYPE: u32 = 67;
/// `hasIccCard()`.
pub const TELEPHONY_HAS_ICC_CARD: u32 = 68;
/// `hasIccCardUsingSlotIndex(int)`.
pub const TELEPHONY_HAS_ICC_CARD_SLOT: u32 = 69;
/// `getAllCellInfo(String, String)`.
pub const TELEPHONY_GET_ALL_CELL_INFO: u32 = 72;
/// `getDeviceId(String)`.
pub const TELEPHONY_GET_DEVICE_ID: u32 = 146;
/// `getDeviceIdWithFeature(String, String)`.
pub const TELEPHONY_GET_DEVICE_ID_WITH_FEATURE: u32 = 147;
/// `getImeiForSlot(int, String, String)`.
pub const TELEPHONY_GET_IMEI_FOR_SLOT: u32 = 148;
/// `getPrimaryImei(String, String)`.
pub const TELEPHONY_GET_PRIMARY_IMEI: u32 = 149;
/// `getMeidForSlot(int, String, String)`.
pub const TELEPHONY_GET_MEID_FOR_SLOT: u32 = 151;
/// `getServiceStateForSlot(int, boolean, boolean, String, String)`.
pub const TELEPHONY_GET_SERVICE_STATE: u32 = 159;
/// `getSignalStrength(int)`.
pub const TELEPHONY_GET_SIGNAL_STRENGTH: u32 = 190;

/// `TelephonyManager.CALL_STATE_IDLE`.
const CALL_STATE_IDLE: i32 = 0;
/// `TelephonyManager.DATA_ACTIVITY_NONE`.
const DATA_ACTIVITY_NONE: i32 = 0;
/// `TelephonyManager.DATA_DISCONNECTED`.
const DATA_DISCONNECTED: i32 = 0;
/// `TelephonyManager.PHONE_TYPE_GSM`.
const PHONE_TYPE_GSM: i32 = 1;
/// `TelephonyManager.NETWORK_TYPE_UNKNOWN`.
const NETWORK_TYPE_UNKNOWN: i32 = 0;

/// The simulated phone state behind `ITelephony`.
///
/// The default is the historical honest answer (no SIM, radio off), so
/// existing apps keep degrading exactly as before. A session can simulate a
/// different device by writing a small `key = value` file at
/// [`pengudroid_proto::device_profile_path`]; it is re-read on every
/// transaction, which lets an agent change call/SIM/network state while an app
/// is already running.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VirtualDevice {
    pub radio_on: bool,
    pub call_state: i32,
    pub data_activity: i32,
    pub data_state: i32,
    pub phone_type: i32,
    pub network_type: i32,
    pub has_icc: bool,
    pub device_id: Option<String>,
    pub imei: Option<String>,
    pub meid: Option<String>,
}

impl Default for VirtualDevice {
    fn default() -> Self {
        VirtualDevice {
            radio_on: false,
            call_state: CALL_STATE_IDLE,
            data_activity: DATA_ACTIVITY_NONE,
            data_state: DATA_DISCONNECTED,
            phone_type: PHONE_TYPE_GSM,
            network_type: NETWORK_TYPE_UNKNOWN,
            has_icc: false,
            device_id: None,
            imei: None,
            meid: None,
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

impl VirtualDevice {
    /// Parse a profile. Unknown keys are ignored so profiles can carry extra
    /// hints for future virtual sensors; invalid values keep the default.
    pub fn parse(text: &str) -> VirtualDevice {
        let mut dev = VirtualDevice::default();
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
                        dev.radio_on = v;
                    }
                }
                "call_state" | "call" => {
                    dev.call_state = match value.to_ascii_lowercase().as_str() {
                        "idle" => 0,
                        "ringing" => 1,
                        "offhook" | "active" | "in_call" => 2,
                        _ => value.parse().unwrap_or(dev.call_state),
                    };
                }
                "data_activity" => {
                    dev.data_activity = match value.to_ascii_lowercase().as_str() {
                        "none" => 0,
                        "in" => 1,
                        "out" => 2,
                        "inout" | "both" => 3,
                        "dormant" => 4,
                        _ => value.parse().unwrap_or(dev.data_activity),
                    };
                }
                "data_state" => {
                    dev.data_state = match value.to_ascii_lowercase().as_str() {
                        "disconnected" => 0,
                        "connecting" => 1,
                        "connected" => 2,
                        "suspended" => 3,
                        _ => value.parse().unwrap_or(dev.data_state),
                    };
                }
                "phone_type" => {
                    dev.phone_type = match value.to_ascii_lowercase().as_str() {
                        "none" => 0,
                        "gsm" => 1,
                        "cdma" => 2,
                        "sip" => 3,
                        _ => value.parse().unwrap_or(dev.phone_type),
                    };
                }
                "network_type" => {
                    dev.network_type = match value.to_ascii_lowercase().as_str() {
                        "unknown" => 0,
                        "gprs" => 1,
                        "edge" => 2,
                        "umts" => 3,
                        "hsdpa" => 8,
                        "hsupa" => 9,
                        "hspa" => 10,
                        "lte" => 13,
                        "nr" | "5g" => 20,
                        _ => value.parse().unwrap_or(dev.network_type),
                    };
                }
                "has_icc" | "sim" => {
                    if let Some(v) = parse_bool(value) {
                        dev.has_icc = v;
                    }
                }
                "device_id" => {
                    dev.device_id = (!value.is_empty()).then(|| value.to_string());
                }
                "imei" => {
                    dev.imei = (!value.is_empty()).then(|| value.to_string());
                }
                "meid" => {
                    dev.meid = (!value.is_empty()).then(|| value.to_string());
                }
                _ => {}
            }
        }
        dev
    }

    pub fn load() -> VirtualDevice {
        match std::fs::read_to_string(pengudroid_proto::device_profile_path()) {
            Ok(text) => VirtualDevice::parse(&text),
            Err(_) => VirtualDevice::default(),
        }
    }
}

fn bool_reply(v: bool) -> Reply {
    let mut w = ParcelWriter::new();
    w.write_bool(v);
    Reply::ok(w.into_bytes())
}

fn null_string_reply() -> Reply {
    let mut w = ParcelWriter::new();
    w.write_string16(None);
    Reply::ok(w.into_bytes())
}

fn string_reply(v: Option<&str>) -> Reply {
    let mut w = ParcelWriter::new();
    w.write_string16(v);
    Reply::ok(w.into_bytes())
}

fn null_parcelable_reply() -> Reply {
    let mut w = ParcelWriter::new();
    w.write_null_parcelable();
    Reply::ok(w.into_bytes())
}

fn empty_list_reply() -> Reply {
    let mut w = ParcelWriter::new();
    w.write_empty_list();
    Reply::ok(w.into_bytes())
}

/// Answer an `ITelephony` transaction for the currently configured virtual
/// device (default: no-SIM, radio-off).
///
/// The request `data` is not inspected: none of the implemented methods changes
/// its answer based on its arguments, and the reply is a well-formed `Parcel`
/// regardless. Methods outside the implemented subset return `-ENOSYS` so the
/// caller sees an explicit "unsupported" rather than a malformed reply.
pub fn telephony_transact(code: u32, data: &[u8]) -> Reply {
    telephony_transact_with(code, data, &VirtualDevice::load())
}

/// Same as [`telephony_transact`] with an explicit device state, for tests and
/// callers that already loaded the profile.
pub fn telephony_transact_with(code: u32, _data: &[u8], dev: &VirtualDevice) -> Reply {
    match code {
        TELEPHONY_IS_RADIO_ON => bool_reply(dev.radio_on),
        TELEPHONY_GET_CALL_STATE => i32_reply(dev.call_state),
        TELEPHONY_GET_DATA_ACTIVITY => i32_reply(dev.data_activity),
        TELEPHONY_GET_DATA_STATE => i32_reply(dev.data_state),
        TELEPHONY_GET_ACTIVE_PHONE_TYPE => i32_reply(dev.phone_type),
        TELEPHONY_GET_NETWORK_TYPE
        | TELEPHONY_GET_DATA_NETWORK_TYPE
        | TELEPHONY_GET_VOICE_NETWORK_TYPE => i32_reply(dev.network_type),
        TELEPHONY_HAS_ICC_CARD | TELEPHONY_HAS_ICC_CARD_SLOT => bool_reply(dev.has_icc),
        TELEPHONY_GET_ALL_CELL_INFO => empty_list_reply(),
        TELEPHONY_GET_DEVICE_ID | TELEPHONY_GET_DEVICE_ID_WITH_FEATURE => {
            string_reply(dev.device_id.as_deref())
        }
        TELEPHONY_GET_IMEI_FOR_SLOT | TELEPHONY_GET_PRIMARY_IMEI => {
            string_reply(dev.imei.as_deref().or(dev.device_id.as_deref()))
        }
        TELEPHONY_GET_MEID_FOR_SLOT => string_reply(dev.meid.as_deref()),
        TELEPHONY_GET_SERVICE_STATE | TELEPHONY_GET_SIGNAL_STRENGTH => null_parcelable_reply(),
        _ => Reply::unsupported(),
    }
}

// ---------------------------------------------------------------------------
// Camera (STUB)
// ---------------------------------------------------------------------------

pub const CAMERA_GET_NUMBER_OF_CAMERAS: u32 = 1;
pub const CAMERA_GET_CAMERA_INFO: u32 = 2;
pub const CAMERA_CONNECT: u32 = 3;

/// Zero cameras. `CameraManager.getCameraIdList()` will therefore return an
/// empty array rather than throwing, which is exactly what a device without a
/// camera does.
pub fn camera_transact(code: u32, _data: &[u8]) -> Reply {
    match code {
        CAMERA_GET_NUMBER_OF_CAMERAS => i32_reply(0),
        CAMERA_GET_CAMERA_INFO | CAMERA_CONNECT => Reply::unsupported(),
        _ => Reply::unsupported(),
    }
}

// ---------------------------------------------------------------------------
// ActivityManager (STUB)
// ---------------------------------------------------------------------------

pub const AM_START_ACTIVITY: u32 = 1;
pub const AM_GET_TASKS: u32 = 2;
pub const AM_FORCE_STOP_PACKAGE: u32 = 3;

pub fn activity_manager_transact(code: u32, _data: &[u8]) -> Reply {
    match code {
        AM_START_ACTIVITY => {
            // Report "started" (status 0) but do not actually launch anything
            // yet: the MVP `pengudroid run` path drives that from the CLI.
            empty_ok()
        }
        AM_FORCE_STOP_PACKAGE => empty_ok(),
        AM_GET_TASKS => Reply::ok(0i32.to_le_bytes().to_vec()), // 0 tasks
        _ => Reply::unsupported(),
    }
}

// ---------------------------------------------------------------------------
// PackageManager (STUB)
// ---------------------------------------------------------------------------

pub const PM_GET_PACKAGE_INFO: u32 = 1;
pub const PM_RESOLVE_INTENT: u32 = 2;
pub const PM_GET_INSTALLED_PACKAGES: u32 = 3;

pub fn package_manager_transact(code: u32, _data: &[u8]) -> Reply {
    match code {
        PM_GET_INSTALLED_PACKAGES => Reply::ok(0i32.to_le_bytes().to_vec()),
        PM_GET_PACKAGE_INFO | PM_RESOLVE_INTENT => Reply::unsupported(),
        _ => Reply::unsupported(),
    }
}

// ---------------------------------------------------------------------------
// SurfaceFlinger (STUB)
// ---------------------------------------------------------------------------

/// In the real system SurfaceFlinger composites layers. PenguDroid does **not**
/// route apps through SurfaceFlinger at all: the graphics broker
/// (see [`crate::graphics`]) translates `BufferQueue`/EGL usage straight to
/// Wayland. These handlers only exist to answer introspection calls.
pub const SF_GET_DISPLAY_INFO: u32 = 1;
pub const SF_CREATE_SURFACE: u32 = 2;

pub fn surface_composer_transact(code: u32, data: &[u8]) -> Reply {
    match code {
        SF_GET_DISPLAY_INFO => {
            // width:u32, height:u32, refresh_mhz:u32 — a plausible 1920×1080@60.
            let mut out = Vec::new();
            out.extend_from_slice(&1920u32.to_le_bytes());
            out.extend_from_slice(&1080u32.to_le_bytes());
            out.extend_from_slice(&60000u32.to_le_bytes());
            Reply::ok(out)
        }
        SF_CREATE_SURFACE => {
            // Echo back a surface token derived from the request payload.
            let token = data.iter().fold(0u32, |acc, b| acc.wrapping_mul(31).wrapping_add(*b as u32));
            Reply::ok(token.to_le_bytes().to_vec())
        }
        _ => Reply::unsupported(),
    }
}

/// Clamp a reply payload so a peer cannot force unbounded memory use.
pub fn clamp(reply: Reply) -> Reply {
    if reply.data.len() > MAX_REPLY {
        Reply { status: reply.status, data: reply.data[..MAX_REPLY].to_vec() }
    } else {
        reply
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn telephony_radio_is_off() {
        // `isRadioOn` returns a marshalled `boolean` (a 32-bit 0).
        assert_eq!(telephony_transact(TELEPHONY_IS_RADIO_ON, &[]), bool_reply(false));
    }

    #[test]
    fn telephony_reports_a_no_sim_device() {
        assert_eq!(telephony_transact(TELEPHONY_GET_CALL_STATE, &[]), i32_reply(0));
        assert_eq!(telephony_transact(TELEPHONY_HAS_ICC_CARD, &[]), bool_reply(false));
        assert_eq!(telephony_transact(TELEPHONY_GET_ACTIVE_PHONE_TYPE, &[]), i32_reply(1));
        // A device id is a `null` string (length -1).
        assert_eq!(
            telephony_transact(TELEPHONY_GET_DEVICE_ID, &[]).data,
            (-1i32).to_le_bytes().to_vec()
        );
        // Cell info is an empty list.
        assert_eq!(telephony_transact(TELEPHONY_GET_ALL_CELL_INFO, &[]).data, 0i32.to_le_bytes().to_vec());
    }

    #[test]
    fn telephony_unknown_code_is_unsupported() {
        assert_eq!(telephony_transact(9999, &[]), Reply::unsupported());
    }

    #[test]
    fn virtual_device_profile_can_simulate_ringing_sim_phone() {
        let dev = VirtualDevice::parse(
            "# simulated phone\nradio_on = yes\ncall = ringing\nsim = on\n\
             network_type = lte\nimei = 350000000000001\nmeid = A0000000000001\n",
        );
        assert!(dev.radio_on);
        assert_eq!(dev.call_state, 1);
        assert!(dev.has_icc);
        assert_eq!(dev.network_type, 13);
        assert_eq!(
            telephony_transact_with(TELEPHONY_GET_CALL_STATE, &[], &dev),
            i32_reply(1)
        );
        assert_eq!(
            telephony_transact_with(TELEPHONY_IS_RADIO_ON, &[], &dev),
            bool_reply(true)
        );
        assert_eq!(
            telephony_transact_with(TELEPHONY_HAS_ICC_CARD, &[], &dev),
            bool_reply(true)
        );
        assert_eq!(
            telephony_transact_with(TELEPHONY_GET_NETWORK_TYPE, &[], &dev),
            i32_reply(13)
        );
        assert_eq!(
            telephony_transact_with(TELEPHONY_GET_PRIMARY_IMEI, &[], &dev).data,
            string_reply(Some("350000000000001")).data
        );
        assert_eq!(
            telephony_transact_with(TELEPHONY_GET_DEVICE_ID, &[], &dev).data,
            string_reply(None).data
        );
        assert_eq!(
            telephony_transact_with(TELEPHONY_GET_MEID_FOR_SLOT, &[], &dev).data,
            string_reply(Some("A0000000000001")).data
        );
    }

    #[test]
    fn virtual_device_defaults_are_offline_and_bad_values_ignored() {
        let dev = VirtualDevice::parse("radio_on = maybe\ncall_state = bogus\nunknown = 1\n");
        assert_eq!(dev, VirtualDevice::default());
    }

    #[test]
    fn surface_composer_returns_display() {
        let r = surface_composer_transact(SF_GET_DISPLAY_INFO, &[]);
        assert_eq!(r.data.len(), 12);
        assert_eq!(&r.data[0..4], &1920u32.to_le_bytes());
    }

    #[test]
    fn clamp_truncates() {
        let big = Reply::ok(vec![0u8; MAX_REPLY + 100]);
        assert_eq!(clamp(big).data.len(), MAX_REPLY);
    }
}
