//! HID gamepad report: descriptor and encoding (platform independent).

/// Button bits. HID button N = bit N-1.
pub mod btn {
    pub const A: u16 = 1 << 0;
    pub const B: u16 = 1 << 1;
    pub const X: u16 = 1 << 2;
    pub const Y: u16 = 1 << 3;
    pub const LB: u16 = 1 << 4;
    pub const RB: u16 = 1 << 5;
    pub const VIEW: u16 = 1 << 6;
    pub const MENU: u16 = 1 << 7;
    pub const LS: u16 = 1 << 8;
    pub const RS: u16 = 1 << 9;
    pub const STEAM: u16 = 1 << 10;
    pub const L4: u16 = 1 << 11;
    pub const R4: u16 = 1 << 12;
    pub const L5: u16 = 1 << 13;
    pub const R5: u16 = 1 << 14;
    pub const QAM: u16 = 1 << 15;
}

pub mod dpad {
    pub const UP: u8 = 1;
    pub const DOWN: u8 = 2;
    pub const LEFT: u8 = 4;
    pub const RIGHT: u8 = 8;
}

/// Gamepad state in HID conventions: sticks are -32768..32767 with +x = right
/// and +y = DOWN; triggers 0..255.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pad {
    pub buttons: u16,
    pub dpad: u8,
    pub lx: i16,
    pub ly: i16,
    pub rx: i16,
    pub ry: i16,
    pub lt: u8,
    pub rt: u8,
}

pub const REPORT_ID: u8 = 1;
pub const REPORT_LEN: usize = 13;

#[rustfmt::skip]
pub const REPORT_MAP: &[u8] = &[
    0x05, 0x01,             // Usage Page (Generic Desktop)
    0x09, 0x05,             // Usage (Game Pad)
    0xA1, 0x01,             // Collection (Application)
    0x85, REPORT_ID,        //   Report ID
    // 16 buttons
    0x05, 0x09,             //   Usage Page (Button)
    0x19, 0x01,             //   Usage Minimum (1)
    0x29, 0x10,             //   Usage Maximum (16)
    0x15, 0x00,             //   Logical Minimum (0)
    0x25, 0x01,             //   Logical Maximum (1)
    0x75, 0x01,             //   Report Size (1)
    0x95, 0x10,             //   Report Count (16)
    0x81, 0x02,             //   Input (Data,Var,Abs)
    // D-pad as hat switch (4 bits) + 4 bits padding
    0x05, 0x01,             //   Usage Page (Generic Desktop)
    0x09, 0x39,             //   Usage (Hat switch)
    0x15, 0x00,             //   Logical Minimum (0)
    0x25, 0x07,             //   Logical Maximum (7)
    0x35, 0x00,             //   Physical Minimum (0)
    0x46, 0x3B, 0x01,       //   Physical Maximum (315)
    0x65, 0x14,             //   Unit (Degrees)
    0x75, 0x04,             //   Report Size (4)
    0x95, 0x01,             //   Report Count (1)
    0x81, 0x42,             //   Input (Data,Var,Abs,Null)
    0x65, 0x00,             //   Unit (None)
    0x45, 0x00,             //   Physical Maximum (0)
    0x75, 0x04,             //   Report Size (4)
    0x95, 0x01,             //   Report Count (1)
    0x81, 0x03,             //   Input (Const)
    // Sticks: X, Y (left), Z, Rz (right), 16-bit signed
    0x09, 0x30,             //   Usage (X)
    0x09, 0x31,             //   Usage (Y)
    0x09, 0x32,             //   Usage (Z)
    0x09, 0x35,             //   Usage (Rz)
    0x16, 0x00, 0x80,       //   Logical Minimum (-32768)
    0x26, 0xFF, 0x7F,       //   Logical Maximum (32767)
    0x75, 0x10,             //   Report Size (16)
    0x95, 0x04,             //   Report Count (4)
    0x81, 0x02,             //   Input (Data,Var,Abs)
    // Triggers: Rx (left), Ry (right), 8-bit
    0x09, 0x33,             //   Usage (Rx)
    0x09, 0x34,             //   Usage (Ry)
    0x15, 0x00,             //   Logical Minimum (0)
    0x26, 0xFF, 0x00,       //   Logical Maximum (255)
    0x75, 0x08,             //   Report Size (8)
    0x95, 0x02,             //   Report Count (2)
    0x81, 0x02,             //   Input (Data,Var,Abs)
    0xC0,                   // End Collection
];

/// D-pad bits -> hat value (0 = N, clockwise to 7 = NW, 8 = centered/null).
pub fn hat(d: u8) -> u8 {
    let u = d & dpad::UP != 0 && d & dpad::DOWN == 0;
    let dn = d & dpad::DOWN != 0 && d & dpad::UP == 0;
    let l = d & dpad::LEFT != 0 && d & dpad::RIGHT == 0;
    let r = d & dpad::RIGHT != 0 && d & dpad::LEFT == 0;
    match (u, dn, l, r) {
        (true, _, false, false) => 0,
        (true, _, _, true) => 1,
        (true, _, true, _) => 7,
        (_, true, false, false) => 4,
        (_, true, _, true) => 3,
        (_, true, true, _) => 5,
        (_, _, false, true) => 2,
        (_, _, true, false) => 6,
        _ => 8,
    }
}

/// Report characteristic value (HOGP: without the report ID byte).
pub fn encode(p: &Pad) -> [u8; REPORT_LEN] {
    let mut b = [0u8; REPORT_LEN];
    b[0..2].copy_from_slice(&p.buttons.to_le_bytes());
    b[2] = hat(p.dpad);
    b[3..5].copy_from_slice(&p.lx.to_le_bytes());
    b[5..7].copy_from_slice(&p.ly.to_le_bytes());
    b[7..9].copy_from_slice(&p.rx.to_le_bytes());
    b[9..11].copy_from_slice(&p.ry.to_le_bytes());
    b[11] = p.lt;
    b[12] = p.rt;
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sum the input bits the descriptor declares; must equal REPORT_LEN bytes.
    #[test]
    fn descriptor_matches_report_len() {
        let (mut size, mut count, mut bits, mut i) = (0u32, 0u32, 0u32, 0usize);
        let d = REPORT_MAP;
        while i < d.len() {
            let tag = d[i];
            let n = match tag & 0x03 { 3 => 4, x => x as usize };
            let mut v = 0u32;
            for k in 0..n {
                v |= (d[i + 1 + k] as u32) << (8 * k);
            }
            match tag & 0xFC {
                0x74 => size = v,
                0x94 => count = v,
                0x80 => bits += size * count,
                _ => {}
            }
            i += 1 + n;
        }
        assert_eq!(bits, (REPORT_LEN * 8) as u32);
    }

    #[test]
    fn hat_directions() {
        use dpad::*;
        assert_eq!(hat(0), 8);
        assert_eq!(hat(UP), 0);
        assert_eq!(hat(UP | RIGHT), 1);
        assert_eq!(hat(RIGHT), 2);
        assert_eq!(hat(DOWN | RIGHT), 3);
        assert_eq!(hat(DOWN), 4);
        assert_eq!(hat(DOWN | LEFT), 5);
        assert_eq!(hat(LEFT), 6);
        assert_eq!(hat(UP | LEFT), 7);
        assert_eq!(hat(UP | DOWN), 8);
    }

    #[test]
    fn encode_layout() {
        let p = Pad { buttons: btn::A | btn::QAM, dpad: dpad::LEFT, lx: -1, ly: 2, rx: 3, ry: -32768, lt: 10, rt: 255 };
        let r = encode(&p);
        assert_eq!(r, [0x01, 0x80, 6, 0xFF, 0xFF, 2, 0, 3, 0, 0x00, 0x80, 10, 255]);
    }
}
