//! Reading the Steam Deck controls.
//!
//! Default source: the controller's hidraw node (Valve 28DE:1205). hidraw is not
//! exclusive, so this keeps working while Steam itself is using the controller
//! (Game Mode). Report layout follows the kernel's hid-steam driver.
//!
//! Fallback source: evdev gamepads (e.g. Steam's virtual Xbox pad).

use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::Read;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use evdev::{AbsoluteAxisType, Device, EventType, Key};
use tokio::sync::watch;

use crate::hid::{btn, dpad, Pad};

const DECK_HID_ID: &str = "000028DE:00001205";

fn publish(tx: &watch::Sender<Pad>, pad: Pad) {
    tx.send_if_modified(|cur| {
        if *cur != pad {
            *cur = pad;
            true
        } else {
            false
        }
    });
}

// ---------------------------------------------------------------- hidraw

fn le16(d: &[u8], i: usize) -> i16 {
    i16::from_le_bytes([d[i], d[i + 1]])
}

fn trigger(v: i16) -> u8 {
    (v.max(0) as u32 * 255 / 32767).min(255) as u8
}

/// Parse a Steam Deck input report (type 0x09, 64 bytes).
pub fn parse_deck_report(d: &[u8]) -> Option<Pad> {
    if d.len() < 56 || d[0] != 0x01 || d[2] != 0x09 {
        return None;
    }
    let (b8, b9, b10, b11, b13, b14) = (d[8], d[9], d[10], d[11], d[13], d[14]);
    let bit = |byte: u8, n: u8| byte & (1 << n) != 0;
    let mut buttons = 0u16;
    let mut set = |on: bool, b: u16| {
        if on {
            buttons |= b
        }
    };
    set(bit(b8, 2), btn::RB);
    set(bit(b8, 3), btn::LB);
    set(bit(b8, 4), btn::Y);
    set(bit(b8, 5), btn::B);
    set(bit(b8, 6), btn::X);
    set(bit(b8, 7), btn::A);
    set(bit(b9, 4), btn::VIEW);
    set(bit(b9, 5), btn::STEAM);
    set(bit(b9, 6), btn::MENU);
    set(bit(b9, 7), btn::R5);
    set(bit(b10, 0), btn::L5);
    set(bit(b10, 6), btn::LS);
    set(bit(b11, 2), btn::RS);
    set(bit(b13, 1), btn::L4);
    set(bit(b13, 2), btn::R4);
    set(bit(b14, 2), btn::QAM);

    let mut dp = 0u8;
    if bit(b9, 0) { dp |= dpad::UP }
    if bit(b9, 1) { dp |= dpad::RIGHT }
    if bit(b9, 2) { dp |= dpad::LEFT }
    if bit(b9, 3) { dp |= dpad::DOWN }

    Some(Pad {
        buttons,
        dpad: dp,
        lx: le16(d, 48),
        ly: le16(d, 50).saturating_neg(), // Deck: +y = up; HID: +y = down
        rx: le16(d, 52),
        ry: le16(d, 54).saturating_neg(),
        lt: trigger(le16(d, 44)),
        rt: trigger(le16(d, 46)),
    })
}

/// Start a reader thread for every hidraw node of the Deck controller.
pub fn spawn_hidraw(tx: watch::Sender<Pad>, dump: bool) -> Result<usize, String> {
    let dir = fs::read_dir("/sys/class/hidraw").map_err(|e| format!("/sys/class/hidraw: {e}"))?;
    let tx = Arc::new(tx);
    let mut started = 0;
    for entry in dir.flatten() {
        let uevent = fs::read_to_string(entry.path().join("device/uevent")).unwrap_or_default();
        if !uevent.to_uppercase().contains(DECK_HID_ID) {
            continue;
        }
        let node = format!("/dev/{}", entry.file_name().to_string_lossy());
        let mut file = match File::open(&node) {
            Ok(f) => f,
            Err(e) => {
                eprintln!("không mở được {node}: {e}");
                continue;
            }
        };
        started += 1;
        let tx = tx.clone();
        thread::spawn(move || {
            let mut buf = [0u8; 64];
            let mut last_raw = [0u8; 8];
            let mut announced = false;
            loop {
                match file.read(&mut buf) {
                    Ok(n) => {
                        let Some(pad) = parse_deck_report(&buf[..n]) else { continue };
                        if !announced {
                            announced = true;
                            println!("đang đọc tay cầm Deck từ {node}");
                        }
                        if dump && buf[8..16] != last_raw {
                            last_raw.copy_from_slice(&buf[8..16]);
                            println!("raw[8..16]={:02x?} -> {pad:?}", &buf[8..16]);
                        }
                        publish(&tx, pad);
                    }
                    Err(e) => {
                        eprintln!("lỗi đọc {node}: {e}");
                        return;
                    }
                }
            }
        });
    }
    Ok(started)
}

// ---------------------------------------------------------------- evdev

const ABS_COUNT: usize = 0x40;
const ABS_X: usize = 0x00;
const ABS_Y: usize = 0x01;
const ABS_Z: usize = 0x02;
const ABS_RX: usize = 0x03;
const ABS_RY: usize = 0x04;
const ABS_RZ: usize = 0x05;
const ABS_HAT0X: usize = 0x10;
const ABS_HAT0Y: usize = 0x11;
const ABS_HAT2X: usize = 0x14;
const ABS_HAT2Y: usize = 0x15;

fn is_gamepad(dev: &Device) -> bool {
    dev.supported_keys().map_or(false, |k| k.contains(Key::BTN_SOUTH))
        && dev.supported_absolute_axes().map_or(false, |a| a.contains(AbsoluteAxisType::ABS_X))
}

pub fn list_devices() {
    for (path, dev) in evdev::enumerate() {
        println!(
            "{}  {:<40} {}",
            path.display(),
            dev.name().unwrap_or("?"),
            if is_gamepad(&dev) { "[gamepad]" } else { "" }
        );
    }
    if let Ok(dir) = fs::read_dir("/sys/class/hidraw") {
        for e in dir.flatten() {
            let ue = fs::read_to_string(e.path().join("device/uevent")).unwrap_or_default();
            if ue.to_uppercase().contains(DECK_HID_ID) {
                println!("/dev/{}  Steam Deck controller (hidraw)", e.file_name().to_string_lossy());
            }
        }
    }
}

struct EvState {
    keys: u16,
    dpad: u8,
    lt_digital: bool,
    rt_digital: bool,
    abs: [i32; ABS_COUNT],
    range: [(i32, i32); ABS_COUNT],
    has: [bool; ABS_COUNT],
    lt_axis: Option<usize>,
    rt_axis: Option<usize>,
}

impl EvState {
    fn new(dev: &Device) -> std::io::Result<Self> {
        let st = dev.get_abs_state()?;
        let mut s = EvState {
            keys: 0,
            dpad: 0,
            lt_digital: false,
            rt_digital: false,
            abs: [0; ABS_COUNT],
            range: [(0, 0); ABS_COUNT],
            has: [false; ABS_COUNT],
            lt_axis: None,
            rt_axis: None,
        };
        if let Some(axes) = dev.supported_absolute_axes() {
            for ax in axes.iter() {
                let i = ax.0 as usize;
                if i < ABS_COUNT {
                    s.has[i] = true;
                    s.abs[i] = st[i].value;
                    s.range[i] = (st[i].minimum, st[i].maximum);
                }
            }
        }
        let pick = |c: &[usize]| c.iter().copied().find(|&i| s.has[i]);
        // ABS_Z/RZ are triggers only when the right stick is on RX/RY (xpad style).
        (s.lt_axis, s.rt_axis) = if s.has[ABS_RX] {
            (pick(&[ABS_Z, ABS_HAT2Y]), pick(&[ABS_RZ, ABS_HAT2X]))
        } else {
            (pick(&[ABS_HAT2Y]), pick(&[ABS_HAT2X]))
        };
        if let Ok(keys) = dev.get_key_state() {
            for k in keys.iter() {
                s.key(k.code(), true);
            }
        }
        Ok(s)
    }

    fn key(&mut self, code: u16, down: bool) {
        let (bits, is_dpad) = match code {
            0x130 => (btn::A as u32, false),
            0x131 => (btn::B as u32, false),
            0x133 => (btn::X as u32, false),
            0x134 => (btn::Y as u32, false),
            0x136 => (btn::LB as u32, false),
            0x137 => (btn::RB as u32, false),
            0x13a => (btn::VIEW as u32, false),
            0x13b => (btn::MENU as u32, false),
            0x13c => (btn::STEAM as u32, false),
            0x13d => (btn::LS as u32, false),
            0x13e => (btn::RS as u32, false),
            0x220 => (dpad::UP as u32, true),
            0x221 => (dpad::DOWN as u32, true),
            0x222 => (dpad::LEFT as u32, true),
            0x223 => (dpad::RIGHT as u32, true),
            0x138 => {
                self.lt_digital = down;
                return;
            }
            0x139 => {
                self.rt_digital = down;
                return;
            }
            _ => return,
        };
        if is_dpad {
            let b = bits as u8;
            if down { self.dpad |= b } else { self.dpad &= !b }
        } else {
            let b = bits as u16;
            if down { self.keys |= b } else { self.keys &= !b }
        }
    }

    fn stick(&self, i: usize) -> i16 {
        let (min, max) = self.range[i];
        if !self.has[i] || max <= min {
            return 0;
        }
        let c = (min as f32 + max as f32) / 2.0;
        let h = (max as f32 - min as f32) / 2.0;
        (((self.abs[i] as f32 - c) / h).clamp(-1.0, 1.0) * 32767.0).round() as i16
    }

    fn trig(&self, axis: Option<usize>, digital: bool) -> u8 {
        if digital {
            return 255;
        }
        axis.map_or(0, |i| {
            let (min, max) = self.range[i];
            if max <= min {
                return 0;
            }
            (((self.abs[i] - min) as f32 / (max - min) as f32).clamp(0.0, 1.0) * 255.0).round() as u8
        })
    }

    fn pad(&self) -> Pad {
        let mut dp = self.dpad;
        if self.has[ABS_HAT0X] {
            let (hx, hy) = (self.abs[ABS_HAT0X], self.abs[ABS_HAT0Y]);
            if hx < 0 { dp |= dpad::LEFT }
            if hx > 0 { dp |= dpad::RIGHT }
            if hy < 0 { dp |= dpad::UP }
            if hy > 0 { dp |= dpad::DOWN }
        }
        // Linux and HID agree: +y = down, so no inversion here.
        Pad {
            buttons: self.keys,
            dpad: dp,
            lx: self.stick(ABS_X),
            ly: self.stick(ABS_Y),
            rx: self.stick(ABS_RX),
            ry: self.stick(ABS_RY),
            lt: self.trig(self.lt_axis, self.lt_digital),
            rt: self.trig(self.rt_axis, self.rt_digital),
        }
    }
}

type Slots = Arc<Mutex<HashMap<PathBuf, Pad>>>;

fn spawn_evdev_reader(path: PathBuf, mut dev: Device, slots: Slots) {
    thread::spawn(move || {
        let name = dev.name().unwrap_or("?").to_string();
        let mut st = match EvState::new(&dev) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("bỏ qua {} ({name}): {e}", path.display());
                slots.lock().unwrap().remove(&path);
                return;
            }
        };
        println!("đang đọc {} ({name})", path.display());
        loop {
            match dev.fetch_events() {
                Ok(evs) => {
                    for ev in evs {
                        match ev.event_type() {
                            EventType::KEY => st.key(ev.code(), ev.value() != 0),
                            EventType::ABSOLUTE if (ev.code() as usize) < ABS_COUNT => {
                                st.abs[ev.code() as usize] = ev.value()
                            }
                            _ => {}
                        }
                    }
                    slots.lock().unwrap().insert(path.clone(), st.pad());
                }
                Err(e) => {
                    eprintln!("mất thiết bị {} ({name}): {e}", path.display());
                    break;
                }
            }
        }
        slots.lock().unwrap().remove(&path);
    });
}

/// Read every evdev gamepad (rescanning for new ones) and publish the merged state.
pub fn spawn_evdev(tx: watch::Sender<Pad>) {
    thread::spawn(move || {
        let slots: Slots = Arc::new(Mutex::new(HashMap::new()));
        let mut known: HashSet<PathBuf> = HashSet::new();
        let mut tick = 0u32;
        loop {
            if tick % 500 == 0 {
                let active: HashSet<PathBuf> = slots.lock().unwrap().keys().cloned().collect();
                known.retain(|p| active.contains(p));
                for (path, dev) in evdev::enumerate().filter(|(_, d)| is_gamepad(d)) {
                    if known.insert(path.clone()) {
                        slots.lock().unwrap().insert(path.clone(), Pad::default());
                        spawn_evdev_reader(path, dev, slots.clone());
                    }
                }
            }
            tick = tick.wrapping_add(1);

            let merged = {
                let s = slots.lock().unwrap();
                let big = |a: i16, b: i16| if (b as i32).abs() > (a as i32).abs() { b } else { a };
                s.values().fold(Pad::default(), |a, p| Pad {
                    buttons: a.buttons | p.buttons,
                    dpad: a.dpad | p.dpad,
                    lx: big(a.lx, p.lx),
                    ly: big(a.ly, p.ly),
                    rx: big(a.rx, p.rx),
                    ry: big(a.ry, p.ry),
                    lt: a.lt.max(p.lt),
                    rt: a.rt.max(p.rt),
                })
            };
            publish(&tx, merged);
            thread::sleep(Duration::from_millis(4));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_deck_report() {
        let mut r = [0u8; 64];
        r[0] = 0x01;
        r[2] = 0x09;
        r[3] = 0x40;
        r[8] = 0x80 | 0x08; // A + LB
        r[9] = 0x01 | 0x40; // dpad up + Menu
        r[13] = 0x02; // L4
        r[44..46].copy_from_slice(&32767i16.to_le_bytes()); // LT full
        r[48..50].copy_from_slice(&1000i16.to_le_bytes()); // LX
        r[50..52].copy_from_slice(&32767i16.to_le_bytes()); // LY up
        r[54..56].copy_from_slice(&(-32768i16).to_le_bytes()); // RY full down
        let p = parse_deck_report(&r).unwrap();
        assert_eq!(p.buttons, btn::A | btn::LB | btn::MENU | btn::L4);
        assert_eq!(p.dpad, dpad::UP);
        assert_eq!(p.lt, 255);
        assert_eq!(p.rt, 0);
        assert_eq!(p.lx, 1000);
        assert_eq!(p.ly, -32767);
        assert_eq!(p.ry, 32767);
    }

    #[test]
    fn ignores_other_reports() {
        let mut r = [0u8; 64];
        r[0] = 0x01;
        r[2] = 0x04; // not an input report
        assert!(parse_deck_report(&r).is_none());
    }
}
