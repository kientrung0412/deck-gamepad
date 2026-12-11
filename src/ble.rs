//! Bluetooth LE HID-over-GATT (HOGP) peripheral, served through BlueZ's D-Bus API.
//!
//! Objects we export:
//!   /org/deckpad/gatt              ObjectManager (the GATT application)
//!     /hid                         HID Service 0x1812
//!       /info  /map  /ctrl         HID Information, Report Map, HID Control Point
//!       /report  (+ /report/ref)   Input Report + Report Reference descriptor
//!     /bat  /bat/level             Battery Service
//!     /dis  /dis/pnp               Device Information (PnP ID)
//!   /org/deckpad/adv0              LE advertisement
//!   /org/deckpad/agent             pairing agent (auto-accept, NoInputNoOutput)

use std::collections::HashMap;

use zbus::object_server::{InterfaceRef, SignalEmitter};
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};
use zbus::{fdo, interface, Connection};

use crate::hid;

const BLUEZ: &str = "org.bluez";
const APP: &str = "/org/deckpad/gatt";
const ADV: &str = "/org/deckpad/adv0";
const AGENT: &str = "/org/deckpad/agent";
pub const REPORT: &str = "/org/deckpad/gatt/hid/report";
pub const BATTERY: &str = "/org/deckpad/gatt/bat/level";

const APPEARANCE_GAMEPAD: u16 = 0x03C4;

fn uuid16(short: u16) -> String {
    format!("0000{short:04x}-0000-1000-8000-00805f9b34fb")
}

fn path(p: &str) -> OwnedObjectPath {
    OwnedObjectPath::try_from(p).expect("valid object path")
}

fn read_offset(options: &HashMap<String, OwnedValue>) -> usize {
    options
        .get("offset")
        .and_then(|v| u16::try_from(v).ok())
        .unwrap_or(0) as usize
}

// ------------------------------------------------------------------ GATT objects

struct Service {
    uuid: String,
}

#[interface(name = "org.bluez.GattService1")]
impl Service {
    #[zbus(property, name = "UUID")]
    fn uuid(&self) -> String {
        self.uuid.clone()
    }
    #[zbus(property)]
    fn primary(&self) -> bool {
        true
    }
}

pub struct Characteristic {
    label: &'static str,
    uuid: String,
    service: OwnedObjectPath,
    flags: Vec<String>,
    value: Vec<u8>,
    notifying: bool,
}

#[interface(name = "org.bluez.GattCharacteristic1")]
impl Characteristic {
    #[zbus(property, name = "UUID")]
    fn uuid(&self) -> String {
        self.uuid.clone()
    }
    #[zbus(property)]
    fn service(&self) -> OwnedObjectPath {
        self.service.clone()
    }
    #[zbus(property)]
    fn flags(&self) -> Vec<String> {
        self.flags.clone()
    }
    #[zbus(property)]
    fn value(&self) -> Vec<u8> {
        self.value.clone()
    }
    #[zbus(property)]
    fn notifying(&self) -> bool {
        self.notifying
    }

    fn read_value(&self, options: HashMap<String, OwnedValue>) -> Vec<u8> {
        let off = read_offset(&options);
        self.value.get(off..).map(<[u8]>::to_vec).unwrap_or_default()
    }

    fn write_value(&mut self, value: Vec<u8>, options: HashMap<String, OwnedValue>) {
        // Only the HID Control Point is writable: 0 = suspend, 1 = exit suspend.
        let _ = options;
        if self.label == "control" {
            let state = if value.first() == Some(&0) { "suspend" } else { "exit suspend" };
            println!("PC báo HID control point: {state}");
        }
    }

    async fn start_notify(&mut self, #[zbus(signal_emitter)] emitter: SignalEmitter<'_>) {
        if !self.notifying {
            self.notifying = true;
            if self.label == "report" {
                println!(">> PC đã kết nối và bắt đầu nhận input tay cầm");
            }
            let _ = self.notifying_changed(&emitter).await;
        }
    }

    async fn stop_notify(&mut self, #[zbus(signal_emitter)] emitter: SignalEmitter<'_>) {
        if self.notifying {
            self.notifying = false;
            if self.label == "report" {
                println!("<< PC ngừng nhận input (ngắt kết nối)");
            }
            let _ = self.notifying_changed(&emitter).await;
        }
    }
}

struct Descriptor {
    uuid: String,
    characteristic: OwnedObjectPath,
    value: Vec<u8>,
}

#[interface(name = "org.bluez.GattDescriptor1")]
impl Descriptor {
    #[zbus(property, name = "UUID")]
    fn uuid(&self) -> String {
        self.uuid.clone()
    }
    #[zbus(property)]
    fn characteristic(&self) -> OwnedObjectPath {
        self.characteristic.clone()
    }
    #[zbus(property)]
    fn flags(&self) -> Vec<String> {
        vec!["read".into()]
    }

    fn read_value(&self, options: HashMap<String, OwnedValue>) -> Vec<u8> {
        let off = read_offset(&options);
        self.value.get(off..).map(<[u8]>::to_vec).unwrap_or_default()
    }
}

// ------------------------------------------------------------------ advertisement

struct Advertisement {
    name: String,
}

#[interface(name = "org.bluez.LEAdvertisement1")]
impl Advertisement {
    fn release(&self) {
        eprintln!("BlueZ đã gỡ quảng bá BLE");
    }
    #[zbus(property, name = "Type")]
    fn kind(&self) -> String {
        "peripheral".into()
    }
    #[zbus(property, name = "ServiceUUIDs")]
    fn service_uuids(&self) -> Vec<String> {
        vec![uuid16(0x1812)]
    }
    #[zbus(property)]
    fn local_name(&self) -> String {
        self.name.clone()
    }
    #[zbus(property)]
    fn appearance(&self) -> u16 {
        APPEARANCE_GAMEPAD
    }
    #[zbus(property)]
    fn discoverable(&self) -> bool {
        true
    }
}

// ------------------------------------------------------------------ pairing agent

/// Accepts pairing without user interaction ("Just Works").
struct Agent;

#[interface(name = "org.bluez.Agent1")]
impl Agent {
    fn release(&self) {}
    fn request_pin_code(&self, device: OwnedObjectPath) -> String {
        println!("ghép đôi {}: dùng PIN 0000", device.as_str());
        "0000".into()
    }
    fn display_pin_code(&self, device: OwnedObjectPath, pincode: String) {
        println!("ghép đôi {}: PIN {pincode}", device.as_str());
    }
    fn request_passkey(&self, device: OwnedObjectPath) -> u32 {
        println!("ghép đôi {}: dùng passkey 000000", device.as_str());
        0
    }
    fn display_passkey(&self, device: OwnedObjectPath, passkey: u32, _entered: u16) {
        println!("ghép đôi {}: passkey {passkey:06}", device.as_str());
    }
    fn request_confirmation(&self, device: OwnedObjectPath, passkey: u32) {
        println!("ghép đôi {}: tự xác nhận mã {passkey:06}", device.as_str());
    }
    fn request_authorization(&self, device: OwnedObjectPath) {
        println!("ghép đôi {}: chấp nhận", device.as_str());
    }
    fn authorize_service(&self, _device: OwnedObjectPath, _uuid: String) {}
    fn cancel(&self) {}
}

// ------------------------------------------------------------------ setup

async fn set_adapter_prop(conn: &Connection, adapter: &str, prop: &str, v: Value<'_>) -> zbus::Result<()> {
    conn.call_method(
        Some(BLUEZ),
        adapter,
        Some("org.freedesktop.DBus.Properties"),
        "Set",
        &("org.bluez.Adapter1", prop, v),
    )
    .await
    .map(|_| ())
}

#[allow(clippy::too_many_arguments)]
async fn add_chr(
    conn: &Connection,
    p: &str,
    label: &'static str,
    uuid: u16,
    service: &str,
    flags: &[&str],
    value: Vec<u8>,
) -> zbus::Result<()> {
    let c = Characteristic {
        label,
        uuid: uuid16(uuid),
        service: path(service),
        flags: flags.iter().map(|s| s.to_string()).collect(),
        value,
        notifying: false,
    };
    conn.object_server().at(p, c).await.map(|_| ())
}

/// Export the GATT app, advertisement and agent, then register them with BlueZ.
pub async fn start(name: &str, adapter: &str, battery: u8) -> Result<Connection, String> {
    let conn = Connection::system().await.map_err(|e| format!("kết nối D-Bus hệ thống: {e}"))?;
    let adapter = format!("/org/bluez/{adapter}");
    let e = |what: &'static str| move |err: zbus::Error| format!("{what}: {err}");

    set_adapter_prop(&conn, &adapter, "Powered", Value::from(true))
        .await
        .map_err(|err| format!("bật Bluetooth ({adapter}): {err}"))?;
    let _ = set_adapter_prop(&conn, &adapter, "Pairable", Value::from(true)).await;

    let srv = conn.object_server();
    srv.at(APP, fdo::ObjectManager).await.map_err(e("export app"))?;

    // HID service
    let hid_svc = "/org/deckpad/gatt/hid";
    srv.at(hid_svc, Service { uuid: uuid16(0x1812) }).await.map_err(e("export hid"))?;
    // bcdHID 1.11, country 0, flags: NormallyConnectable
    add_chr(&conn, "/org/deckpad/gatt/hid/info", "info", 0x2A4A, hid_svc,
        &["read", "encrypt-read"], vec![0x11, 0x01, 0x00, 0x02]).await.map_err(e("hid info"))?;
    add_chr(&conn, "/org/deckpad/gatt/hid/map", "map", 0x2A4B, hid_svc,
        &["read", "encrypt-read"], hid::REPORT_MAP.to_vec()).await.map_err(e("report map"))?;
    add_chr(&conn, "/org/deckpad/gatt/hid/ctrl", "control", 0x2A4C, hid_svc,
        &["write-without-response"], vec![0]).await.map_err(e("control point"))?;
    add_chr(&conn, REPORT, "report", 0x2A4D, hid_svc,
        &["read", "notify", "encrypt-read"], hid::encode(&hid::Pad::default()).to_vec())
        .await.map_err(e("report"))?;
    srv.at(
        "/org/deckpad/gatt/hid/report/ref",
        Descriptor { uuid: uuid16(0x2908), characteristic: path(REPORT), value: vec![hid::REPORT_ID, 0x01] },
    )
    .await
    .map_err(e("report reference"))?;

    // Battery service
    let bat_svc = "/org/deckpad/gatt/bat";
    srv.at(bat_svc, Service { uuid: uuid16(0x180F) }).await.map_err(e("battery"))?;
    add_chr(&conn, BATTERY, "battery", 0x2A19, bat_svc, &["read", "notify"], vec![battery])
        .await.map_err(e("battery level"))?;

    // Device Information: PnP ID (USB VID source, pid.codes test VID/PID, v1.0)
    let dis_svc = "/org/deckpad/gatt/dis";
    srv.at(dis_svc, Service { uuid: uuid16(0x180A) }).await.map_err(e("device info"))?;
    add_chr(&conn, "/org/deckpad/gatt/dis/pnp", "pnp", 0x2A50, dis_svc, &["read"],
        vec![0x02, 0x09, 0x12, 0x01, 0x00, 0x00, 0x01]).await.map_err(e("pnp id"))?;

    srv.at(ADV, Advertisement { name: name.to_string() }).await.map_err(e("export adv"))?;
    srv.at(AGENT, Agent).await.map_err(e("export agent"))?;

    let no_opts: HashMap<String, Value> = HashMap::new();

    // Agent: not fatal if another one (e.g. Steam's) refuses to give way.
    let agent_path = ObjectPath::try_from(AGENT).unwrap();
    if let Err(err) = conn
        .call_method(Some(BLUEZ), "/org/bluez", Some("org.bluez.AgentManager1"), "RegisterAgent",
            &(&agent_path, "NoInputNoOutput"))
        .await
    {
        eprintln!("cảnh báo: không đăng ký được agent ghép đôi: {err}");
    } else {
        let _ = conn
            .call_method(Some(BLUEZ), "/org/bluez", Some("org.bluez.AgentManager1"),
                "RequestDefaultAgent", &(&agent_path,))
            .await;
    }

    conn.call_method(Some(BLUEZ), adapter.as_str(), Some("org.bluez.GattManager1"),
        "RegisterApplication", &(ObjectPath::try_from(APP).unwrap(), &no_opts))
        .await
        .map_err(|err| format!("đăng ký GATT (HID service): {err}"))?;

    conn.call_method(Some(BLUEZ), adapter.as_str(), Some("org.bluez.LEAdvertisingManager1"),
        "RegisterAdvertisement", &(ObjectPath::try_from(ADV).unwrap(), &no_opts))
        .await
        .map_err(|err| format!("bắt đầu quảng bá BLE: {err}"))?;

    Ok(conn)
}

/// Handle for pushing new values to a notify characteristic.
pub struct Notifier {
    iface: InterfaceRef<Characteristic>,
}

impl Notifier {
    pub async fn new(conn: &Connection, p: &str) -> Result<Self, String> {
        let iface = conn
            .object_server()
            .interface::<_, Characteristic>(p)
            .await
            .map_err(|e| format!("{p}: {e}"))?;
        Ok(Self { iface })
    }

    /// Update the value; emits a notification if it changed. Returns whether it did.
    pub async fn set(&self, value: &[u8]) -> bool {
        let mut c = self.iface.get_mut().await;
        if c.value == value {
            return false;
        }
        c.value = value.to_vec();
        if let Err(e) = c.value_changed(self.iface.signal_emitter()).await {
            eprintln!("gửi notify lỗi: {e}");
        }
        true
    }
}
