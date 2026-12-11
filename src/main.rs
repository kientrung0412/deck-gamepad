//! deck-gamepad: makes a Steam Deck appear to a PC as a standard Bluetooth
//! gamepad (BLE HID / HOGP). Nothing needs to be installed on the PC.

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod hid;

#[cfg(target_os = "linux")]
mod ble;
#[cfg(target_os = "linux")]
mod input;

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("deck-gamepad chỉ chạy trên SteamOS/Linux.");
    std::process::exit(1);
}

#[cfg(target_os = "linux")]
#[tokio::main]
async fn main() {
    if let Err(e) = app::run().await {
        eprintln!("lỗi: {e}");
        std::process::exit(1);
    }
}

#[cfg(target_os = "linux")]
mod app {
    use std::time::{Duration, Instant};

    use tokio::signal::unix::{signal, SignalKind};
    use tokio::sync::watch;
    use tokio::time::{interval, sleep, MissedTickBehavior};

    use crate::hid::{self, btn, Pad};
    use crate::{ble, input};

    /// Minimum gap between notifications (~ one BLE connection event).
    const MIN_GAP: Duration = Duration::from_micros(7500);
    const TOGGLE_HOLD: Duration = Duration::from_millis(1500);

    enum Source {
        Hidraw,
        Evdev,
    }

    struct Args {
        name: String,
        adapter: String,
        source: Source,
        dump: bool,
        swap_xy: bool,
        list: bool,
    }

    fn parse_args() -> Result<Args, String> {
        let mut a = Args {
            name: "Steam Deck Gamepad".into(),
            adapter: "hci0".into(),
            source: Source::Hidraw,
            dump: false,
            swap_xy: false,
            list: false,
        };
        let mut it = std::env::args().skip(1);
        while let Some(arg) = it.next() {
            let mut val = |n: &str| it.next().ok_or(format!("{n} cần một giá trị"));
            match arg.as_str() {
                "--name" => a.name = val("--name")?,
                "--adapter" => a.adapter = val("--adapter")?,
                "--source" => {
                    a.source = match val("--source")?.as_str() {
                        "hidraw" => Source::Hidraw,
                        "evdev" => Source::Evdev,
                        s => return Err(format!("--source không hợp lệ: {s} (hidraw|evdev)")),
                    }
                }
                "--dump" => a.dump = true,
                "--swap-xy" => a.swap_xy = true,
                "--list" => a.list = true,
                "-h" | "--help" => {
                    println!(
                        "deck-gamepad: biến Steam Deck thành tay cầm Bluetooth cho PC\n\n\
                         --name <TÊN>          tên hiện khi dò Bluetooth (mặc định \"Steam Deck Gamepad\")\n\
                         --adapter <hciN>      adapter Bluetooth (mặc định hci0)\n\
                         --source hidraw|evdev nguồn đọc nút (mặc định hidraw)\n\
                         --swap-xy             đổi nút X/Y\n\
                         --dump                in dữ liệu thô để dò lỗi map nút\n\
                         --list                liệt kê thiết bị input rồi thoát\n\n\
                         Giữ View + Menu 1.5 giây để BẬT/TẮT gửi input sang PC."
                    );
                    std::process::exit(0);
                }
                s => return Err(format!("tham số lạ: {s} (xem --help)")),
            }
        }
        Ok(a)
    }

    fn battery_level() -> Option<u8> {
        ["BAT1", "BAT0"].iter().find_map(|b| {
            std::fs::read_to_string(format!("/sys/class/power_supply/{b}/capacity"))
                .ok()?
                .trim()
                .parse::<u8>()
                .ok()
                .map(|v| v.min(100))
        })
    }

    pub async fn run() -> Result<(), String> {
        let args = parse_args()?;
        if args.list {
            input::list_devices();
            return Ok(());
        }

        let (tx, mut rx) = watch::channel(Pad::default());
        match args.source {
            Source::Hidraw => {
                if input::spawn_hidraw(tx, args.dump)? == 0 {
                    return Err("không thấy tay cầm Steam Deck qua hidraw (thử --list hoặc --source evdev)".into());
                }
            }
            Source::Evdev => input::spawn_evdev(tx),
        }

        let conn = ble::start(&args.name, &args.adapter, battery_level().unwrap_or(100)).await?;
        let report = ble::Notifier::new(&conn, ble::REPORT).await?;
        let battery = ble::Notifier::new(&conn, ble::BATTERY).await?;
        println!("Đang phát Bluetooth với tên \"{}\".", args.name);
        println!("Trên PC: Settings > Bluetooth & devices > Add device > Bluetooth > chọn \"{}\".", args.name);
        println!("Giữ View + Menu 1.5 giây để bật/tắt gửi input.");

        let mut sigterm = signal(SignalKind::terminate()).map_err(|e| e.to_string())?;
        let mut sigint = signal(SignalKind::interrupt()).map_err(|e| e.to_string())?;
        let mut poll = interval(Duration::from_millis(50));
        poll.set_missed_tick_behavior(MissedTickBehavior::Skip);
        let mut bat_tick = interval(Duration::from_secs(60));
        bat_tick.set_missed_tick_behavior(MissedTickBehavior::Skip);

        let mut enabled = true;
        let mut combo_since: Option<Instant> = None;
        let mut combo_fired = false;

        loop {
            tokio::select! {
                r = rx.changed() => if r.is_err() { return Err("nguồn input đã dừng".into()) },
                _ = poll.tick() => {}
                _ = bat_tick.tick() => {
                    if let Some(l) = battery_level() { battery.set(&[l]).await; }
                    continue;
                }
                _ = sigterm.recv() => break,
                _ = sigint.recv() => break,
            }

            let mut pad = *rx.borrow_and_update();
            if args.swap_xy {
                let (x, y) = (pad.buttons & btn::X != 0, pad.buttons & btn::Y != 0);
                pad.buttons &= !(btn::X | btn::Y);
                if x { pad.buttons |= btn::Y }
                if y { pad.buttons |= btn::X }
            }

            let combo = btn::VIEW | btn::MENU;
            if pad.buttons & combo == combo {
                let since = *combo_since.get_or_insert_with(Instant::now);
                if !combo_fired && since.elapsed() >= TOGGLE_HOLD {
                    combo_fired = true;
                    enabled = !enabled;
                    println!("gửi input sang PC: {}", if enabled { "BẬT" } else { "TẮT" });
                }
            } else {
                combo_since = None;
                combo_fired = false;
            }

            let out = if enabled { pad } else { Pad::default() };
            if report.set(&hid::encode(&out)).await {
                sleep(MIN_GAP).await; // coalesce bursts; latest state wins
            }
        }

        // Release everything on the PC before leaving; BlueZ drops our
        // advertisement and GATT app when the D-Bus connection closes.
        report.set(&hid::encode(&Pad::default())).await;
        println!("đã dừng.");
        Ok(())
    }
}
