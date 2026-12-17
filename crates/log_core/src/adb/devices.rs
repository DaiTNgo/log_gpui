//! The devices the adb server sees: `host:devices-l` once, and
//! `host:track-devices-l` as a stream of whole lists, one per change.

use super::wire::{AdbConn, AdbError, AdbServer};

/// A device's state as adb reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeviceState {
    Device,
    Unauthorized,
    Offline,
    Authorizing,
    Connecting,
    /// Linux: the USB device may not be opened (missing udev rule); adb's
    /// words follow.
    NoPermissions(String),
    Recovery,
    Sideload,
    Bootloader,
    Rescue,
    Other(String),
}

impl DeviceState {
    pub fn parse(s: &str) -> DeviceState {
        match s {
            "device" => DeviceState::Device,
            "unauthorized" => DeviceState::Unauthorized,
            "offline" => DeviceState::Offline,
            "authorizing" => DeviceState::Authorizing,
            "connecting" => DeviceState::Connecting,
            "recovery" => DeviceState::Recovery,
            "sideload" => DeviceState::Sideload,
            "bootloader" => DeviceState::Bootloader,
            "rescue" => DeviceState::Rescue,
            s if s.starts_with("no permissions") => DeviceState::NoPermissions(s.to_string()),
            s => DeviceState::Other(s.to_string()),
        }
    }

    /// The state in words, for the lists of devices adb sees.
    pub fn words(&self) -> String {
        match self {
            DeviceState::Device => "connected".into(),
            DeviceState::Unauthorized => "waiting for you to allow USB debugging".into(),
            DeviceState::Offline => "offline".into(),
            DeviceState::Authorizing | DeviceState::Connecting => "connecting".into(),
            DeviceState::NoPermissions(_) => "no permissions".into(),
            DeviceState::Recovery => "recovery".into(),
            DeviceState::Sideload => "sideload".into(),
            DeviceState::Bootloader => "bootloader".into(),
            DeviceState::Rescue => "rescue".into(),
            DeviceState::Other(s) => s.clone(),
        }
    }
}

/// How the server reaches a device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    Usb,
    WiFi,
    Emulator,
}

impl Reach {
    pub fn of_serial(serial: &str) -> Reach {
        if serial.starts_with("emulator-") {
            Reach::Emulator
        } else if serial.contains(':') || serial.contains("._adb-tls-connect.") {
            Reach::WiFi
        } else {
            Reach::Usb
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Reach::Usb => "USB",
            Reach::WiFi => "Wi-Fi",
            Reach::Emulator => "Emulator",
        }
    }
}

/// One device the adb server sees.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// The transport's serial: the device's own over USB, `host:port` or an
    /// mDNS name over Wi-Fi, `emulator-5554`.
    pub serial: String,
    pub state: DeviceState,
    /// `model:` as adb writes it (`Pixel_7`); absent while offline.
    pub model: Option<String>,
    pub product: Option<String>,
    pub transport_id: Option<u64>,
    pub reach: Reach,
}

impl Found {
    /// The model for people: `Pixel 7`, else the serial.
    pub fn display_model(&self) -> String {
        match &self.model {
            Some(m) => m.replace('_', " "),
            None => self.serial.clone(),
        }
    }
}

/// A Device name from a model: `Pixel_7` → `pixel-7`.
pub fn device_name_from_model(model: &str) -> String {
    let mut out = String::new();
    for c in model.chars() {
        if c.is_alphanumeric() {
            out.extend(c.to_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_string()
}

const KEYS: [&str; 6] = [" usb:", " product:", " model:", " device:", " transport_id:", " features:"];

/// The lines of `host:devices-l` (or one list of `track-devices-l`).
pub fn parse_devices(text: &str) -> Vec<Found> {
    text.lines().filter_map(parse_line).collect()
}

fn parse_line(line: &str) -> Option<Found> {
    let line = line.trim_end();
    let (serial, rest) = line.split_once(|c: char| c == ' ' || c == '\t')?;
    let rest = format!(" {}", rest.trim_start());
    let state_end = KEYS.iter().filter_map(|k| rest.find(k)).min().unwrap_or(rest.len());
    let state = DeviceState::parse(rest[..state_end].trim());
    let field = |key: &str| {
        rest.find(&format!(" {key}:")).map(|i| {
            let v = &rest[i + key.len() + 2..];
            v.split_whitespace().next().unwrap_or("").to_string()
        })
    };
    Some(Found {
        serial: serial.to_string(),
        state,
        model: field("model"),
        product: field("product"),
        transport_id: field("transport_id").and_then(|t| t.parse().ok()),
        reach: Reach::of_serial(serial),
    })
}

/// What adb sees now.
pub async fn list(server: &AdbServer) -> Result<Vec<Found>, AdbError> {
    Ok(parse_devices(&server.query("host:devices-l").await?))
}

/// The devices adb sees, as they change: the first list at once, then a
/// whole list after each change.
pub struct Tracker {
    conn: AdbConn,
}

impl Tracker {
    pub async fn start(server: &AdbServer) -> Result<Tracker, AdbError> {
        let mut conn = server.connect().await?;
        conn.send("host:track-devices-l").await?;
        Ok(Tracker { conn })
    }

    /// The next list; `Err` once the server went away.
    pub async fn next(&mut self) -> Result<Vec<Found>, AdbError> {
        let block = self.conn.read_block().await?;
        Ok(parse_devices(&String::from_utf8_lossy(&block)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emulator_line() {
        let f = parse_devices(
            "emulator-5554          device product:sdk_gphone64_arm64 model:sdk_gphone64_arm64 device:emu64a transport_id:2\n",
        );
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].serial, "emulator-5554");
        assert_eq!(f[0].state, DeviceState::Device);
        assert_eq!(f[0].model.as_deref(), Some("sdk_gphone64_arm64"));
        assert_eq!(f[0].transport_id, Some(2));
        assert_eq!(f[0].reach, Reach::Emulator);
    }

    #[test]
    fn offline_without_model() {
        let f = parse_devices("emulator-5554          offline transport_id:3\n");
        assert_eq!(f[0].state, DeviceState::Offline);
        assert_eq!(f[0].model, None);
        assert_eq!(f[0].display_model(), "emulator-5554");
    }

    #[test]
    fn usb_wifi_and_no_permissions() {
        let f = parse_devices(concat!(
            "R58N123ABC             unauthorized usb:1-1 transport_id:4\n",
            "192.168.1.20:5555      device product:panther model:Pixel_7 device:panther transport_id:5\n",
            "adb-R58N123ABC-xYz._adb-tls-connect._tcp device product:panther model:Pixel_7 device:panther transport_id:6\n",
            "0123456789ABCDEF       no permissions (missing udev rules? user is in the plugdev group); see [http://developer.android.com/tools/device.html] usb:3-2 transport_id:7\n",
        ));
        assert_eq!(f[0].state, DeviceState::Unauthorized);
        assert_eq!(f[0].reach, Reach::Usb);
        assert_eq!(f[1].reach, Reach::WiFi);
        assert_eq!(f[1].display_model(), "Pixel 7");
        assert_eq!(f[2].reach, Reach::WiFi);
        assert!(matches!(&f[3].state, DeviceState::NoPermissions(s) if s.contains("udev")));
        assert_eq!(f[3].transport_id, Some(7));
    }

    #[test]
    fn names_from_models() {
        assert_eq!(device_name_from_model("Pixel_7"), "pixel-7");
        assert_eq!(device_name_from_model("SM-G991B"), "sm-g991b");
        assert_eq!(device_name_from_model("Galaxy Tab S9 "), "galaxy-tab-s9");
    }

    #[test]
    fn empty_list() {
        assert!(parse_devices("").is_empty());
    }
}
