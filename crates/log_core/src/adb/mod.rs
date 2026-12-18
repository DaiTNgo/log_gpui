//! Android devices through the adb server running on this computer
//! (ADR-0033): its local protocol for everything, the `adb` program only to
//! start a server and to pair.

pub mod advanced;
pub mod appset;
pub mod devices;
pub mod live;
pub mod packages;
pub mod program;
pub mod shell;
pub mod transport;
pub mod wire;

pub use appset::AppSet;
pub use devices::{DeviceState, Found, Reach, Tracker};
pub use live::{AdbCommandSource, AdbConnector, AdbPlace, AdbSession};
pub use shell::{AdbExec, Output};
pub use transport::{PickError, Target};
pub use wire::{AdbConn, AdbError, AdbServer};
