//! Which device a Device is (design decision 4): by its serial, by the
//! Wi-Fi transport adb found for that serial, or by address; and what the
//! device can do (`features`).

use super::devices::{DeviceState, Found};
use super::wire::{AdbError, AdbServer};

/// What a Device keeps to be found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Target {
    /// The device's own serial (`R58N123ABC`, `emulator-5554`); may be empty.
    pub serial: String,
    /// Address for Wi-Fi; empty for USB.
    pub host: String,
    pub port: u16,
}

impl Target {
    pub fn address(&self) -> Option<String> {
        (!self.host.trim().is_empty()).then(|| format!("{}:{}", self.host.trim(), self.port))
    }
}

/// Why no transport was picked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PickError {
    /// adb does not see it (by serial, or by address even after connecting).
    NotSeen,
    /// No serial and no address, and adb sees several devices.
    Several(Vec<Found>),
}

/// The transport for `target` among what adb sees.
pub fn pick(target: &Target, found: &[Found]) -> Result<Found, PickError> {
    let serial = target.serial.trim();
    if !serial.is_empty() {
        if let Some(f) = found.iter().find(|f| f.serial == serial) {
            return Ok(f.clone());
        }
        let mdns = format!("adb-{serial}-");
        if let Some(f) = found.iter().find(|f| f.serial.starts_with(&mdns) && f.serial.contains("._adb-tls-connect.")) {
            return Ok(f.clone());
        }
    }
    if let Some(addr) = target.address() {
        if let Some(f) = found.iter().find(|f| f.serial == addr) {
            return Ok(f.clone());
        }
        return Err(PickError::NotSeen);
    }
    if !serial.is_empty() {
        return Err(PickError::NotSeen);
    }
    match found {
        [] => Err(PickError::NotSeen),
        [one] => Ok(one.clone()),
        many => Err(PickError::Several(many.to_vec())),
    }
}

/// A device reached by address must be the one saved: `Err` with the words
/// to show when its serial (`getprop ro.serialno`) is another.
pub fn check_serial(device_name: &str, target: &Target, reached: &Found, actual: &str) -> Result<(), String> {
    let saved = target.serial.trim();
    let actual = actual.trim();
    if saved.is_empty() || actual.is_empty() || actual == saved || reached.serial == saved {
        return Ok(());
    }
    Err(format!("{} is another device (serial {actual}), not {device_name} ({saved})", reached.serial))
}

/// `host:connect:<host>:<port>`: adb answers OKAY with a sentence either way;
/// `Ok` when it says it is connected.
pub async fn connect_wifi(server: &AdbServer, addr: &str) -> Result<String, String> {
    let text = server.query(&format!("host:connect:{addr}")).await.map_err(|e| e.to_string())?;
    let t = text.trim().to_string();
    if t.starts_with("connected to") || t.starts_with("already connected") {
        Ok(t)
    } else {
        Err(t)
    }
}

/// `host:mdns:services`: what the adb server found by mDNS, one service a line
/// (`adb-R58N-xxxx  _adb-tls-connect._tcp  192.168.1.23:41234`); empty while it found none.
pub async fn mdns_services(server: &AdbServer) -> Result<String, String> {
    server.query("host:mdns:services").await.map_err(|e| e.to_string())
}

/// Words for a state that is waited out (the device may become ready).
pub fn waiting_words(state: &DeviceState) -> Option<&'static str> {
    match state {
        DeviceState::Unauthorized => Some("Allow USB debugging on the device: unlock it and tap Allow"),
        DeviceState::Offline => {
            Some("The device is offline: unplug it and plug it back, or restart Wireless debugging")
        }
        DeviceState::Authorizing | DeviceState::Connecting => Some("Waiting for the device to answer"),
        _ => None,
    }
}

/// Words for a state the user must change; `None` for a state that is ready
/// or waited out.
pub fn stopping_words(state: &DeviceState) -> Option<String> {
    match state {
        DeviceState::NoPermissions(_) => Some(
            "This computer may not open the device: add a udev rule for it, or add yourself to the plugdev group".into(),
        ),
        DeviceState::Recovery => Some("The device is in recovery mode".into()),
        DeviceState::Sideload => Some("The device is in sideload mode".into()),
        DeviceState::Bootloader => Some("The device is in bootloader mode".into()),
        DeviceState::Rescue => Some("The device is in rescue mode".into()),
        DeviceState::Other(s) => Some(format!("The device is {s}")),
        _ => None,
    }
}

/// Words when adb does not see a device reached over USB.
pub fn not_seen_words(windows: bool) -> String {
    let mut out = "Not plugged in, or USB debugging is off (Settings › Developer options)".to_string();
    if windows {
        out.push_str(". Windows may need the phone maker's USB driver");
    }
    out
}

/// Whether adb's answer to connect means the device must be paired first.
pub fn needs_pairing(message: &str) -> bool {
    message.contains("failed to authenticate")
}

/// What Test says of a device adb sees, once and waiting for nothing: Ok
/// when it is ready (`Pixel 7 · device`), else why not.
pub fn probe_words(found: &Found) -> Result<String, String> {
    match &found.state {
        DeviceState::Device => Ok(format!("{} · device", found.display_model())),
        DeviceState::Unauthorized => Err("unauthorized: accept the prompt on the phone".into()),
        DeviceState::Offline => Err("offline: unplug it and plug it back, or restart Wireless debugging".into()),
        DeviceState::Authorizing | DeviceState::Connecting => Err("still connecting: try again in a moment".into()),
        other => Err(stopping_words(other).unwrap_or_else(|| other.words())),
    }
}

/// What the device can do (`shell_v2`, `ls_v2`, `abb_exec`, …).
pub async fn features(server: &AdbServer, serial: &str) -> Result<Vec<String>, AdbError> {
    let text = server.query(&format!("host-serial:{serial}:features")).await?;
    Ok(text.trim().split(',').filter(|s| !s.is_empty()).map(str::to_string).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adb::devices::parse_devices;

    fn seen() -> Vec<Found> {
        parse_devices(concat!(
            "R58N123ABC             device usb:1-1 product:panther model:Pixel_7 device:panther transport_id:4\n",
            "adb-9A1B2C-xYz._adb-tls-connect._tcp device product:x model:TV device:x transport_id:5\n",
            "192.168.1.20:5555      device product:y model:Other device:y transport_id:6\n",
        ))
    }

    fn t(serial: &str, host: &str) -> Target {
        Target { serial: serial.into(), host: host.into(), port: 5555 }
    }

    #[test]
    fn by_serial_then_mdns_then_address() {
        assert_eq!(pick(&t("R58N123ABC", ""), &seen()).unwrap().transport_id, Some(4));
        assert_eq!(pick(&t("9A1B2C", ""), &seen()).unwrap().transport_id, Some(5));
        assert_eq!(pick(&t("ZZZ", "192.168.1.20"), &seen()).unwrap().transport_id, Some(6));
        assert_eq!(pick(&t("ZZZ", ""), &seen()), Err(PickError::NotSeen));
        assert_eq!(pick(&t("", "10.0.0.9"), &seen()), Err(PickError::NotSeen));
    }

    #[test]
    fn nothing_saved_takes_the_only_device() {
        let one = &seen()[..1];
        assert_eq!(pick(&t("", ""), one).unwrap().serial, "R58N123ABC");
        assert!(matches!(pick(&t("", ""), &seen()), Err(PickError::Several(v)) if v.len() == 3));
        assert_eq!(pick(&t("", ""), &[]), Err(PickError::NotSeen));
    }

    #[test]
    fn test_says_the_state_in_words() {
        let line = |state: &str| parse_devices(&format!("R58N123ABC {state} usb:1-1 product:panther model:Pixel_7 device:panther transport_id:4\n")).remove(0);
        assert_eq!(probe_words(&line("device")), Ok("Pixel 7 · device".to_string()));
        assert_eq!(probe_words(&line("unauthorized")), Err("unauthorized: accept the prompt on the phone".to_string()));
        assert!(probe_words(&line("offline")).unwrap_err().starts_with("offline"));
        assert_eq!(probe_words(&line("recovery")), Err("The device is in recovery mode".to_string()));
    }

    #[test]
    fn another_phone_at_the_address() {
        let reached = &seen()[2];
        let err = check_serial("pixel-7", &t("R58N123ABC", "192.168.1.20"), reached, "9A1B2C\n").unwrap_err();
        assert_eq!(err, "192.168.1.20:5555 is another device (serial 9A1B2C), not pixel-7 (R58N123ABC)");
        assert!(check_serial("pixel-7", &t("R58N123ABC", "192.168.1.20"), reached, "R58N123ABC").is_ok());
    }
}
