# deck-gamepad: Steam Deck thành tay cầm Bluetooth

Chương trình chỉ chạy trên **Steam Deck**. Deck tự phát sóng như một **tay cầm Bluetooth chuẩn** (BLE HID / HOGP), nên PC ghép đôi như với mọi tay cầm Bluetooth khác. **Không cần cài gì trên PC.**

## Cài trên Deck
1. Chuyển sang Desktop Mode và mở **Konsole**.
2. Tải bản build mới nhất từ mục [Releases](https://github.com/kientrung0412/deck-gamepad/releases), hoặc lấy artifact của lần chạy CI gần nhất, rồi giải nén và cài:
   ```bash
   mkdir -p ~/deck-gamepad && cd ~/deck-gamepad
   tar -xzf ~/Downloads/deck-gamepad-linux-x86_64.tar.gz
   bash install.sh
   ```
   Chương trình sẽ tự chạy mỗi lần bật Deck, kể cả ở Game Mode.
3. Xem log: `journalctl --user -u deck-gamepad -f`

Gỡ cài đặt: `bash install.sh --uninstall`

## Ghép đôi với PC (chỉ làm lần đầu)
Trên Windows: **Settings → Bluetooth & devices → Add device → Bluetooth**, rồi chọn **"Steam Deck Gamepad"**.
Deck tự chấp nhận ghép đôi. Log sẽ báo `PC đã kết nối và bắt đầu nhận input tay cầm`.
Kiểm tra trên PC: chạy `joy.cpl`, chọn tay cầm, bấm **Properties** rồi thử bấm nút.

Nếu PC báo lỗi khi ghép đôi: xoá thiết bị đó khỏi PC, rồi trên Deck chạy `bluetoothctl devices` và `bluetoothctl remove <địa-chỉ-PC>`. Sau đó ghép lại.

## Điều khiển
| Deck | Nút HID |
|---|---|
| A B X Y | 1 2 3 4 |
| L1 R1 | 5 6 |
| View, Menu | 7, 8 |
| Bấm cần trái/phải (L3/R3) | 9, 10 |
| Nút Steam | 11 |
| L4 R4 L5 R5 (nút lưng) | 12 13 14 15 |
| Nút ⋯ (Quick Access) | 16 |
| D-pad | Hat switch |
| Cần trái / phải | X,Y / Z,Rz |
| L2 / R2 (analog) | Rx / Ry |

**Giữ View + Menu 1.5 giây** để BẬT/TẮT việc gửi input sang PC.

## Lưu ý quan trọng
- **Windows nhận đây là tay cầm HID chung (DirectInput), không phải tay cầm Xbox (XInput).**
  - Game chạy qua **Steam trên PC**: Steam Input tự chuyển thành tay cầm Xbox, cấu hình 1 lần trong *Steam → Settings → Controller*.
  - Game ngoài Steam mà chỉ nhận tay cầm Xbox: thêm game đó vào Steam bằng *Add a Non‑Steam Game*.
- Chương trình đọc tay cầm qua hidraw, Steam không chiếm được kênh này nên vẫn chạy được ở Game Mode. Mặt trái là **Deck vẫn nhận nút bấm**. Nên để Deck ở màn hình chờ, hoặc mở một ứng dụng không phản ứng với tay cầm.
- Khi chương trình đang chạy, Deck **tự chấp nhận mọi yêu cầu ghép đôi Bluetooth**. Không dùng thì tắt service: `systemctl --user stop deck-gamepad`.
- Chưa có rung, gyro và trackpad.

## Dò lỗi
| Triệu chứng | Cách xử lý |
|---|---|
| `không thấy tay cầm Steam Deck qua hidraw` | Chạy `deck-gamepad --list`. Thử `--source evdev`. |
| Bấm nút bị lệch hoặc sai | Chạy `systemctl --user stop deck-gamepad`, rồi `~/.local/bin/deck-gamepad --dump` và bấm từng nút. Gửi log đó để sửa bảng map. |
| X/Y bị ngược | Thêm `--swap-xy` |
| PC không thấy "Steam Deck Gamepad" | Bật Bluetooth trên Deck. Kiểm tra `bluetoothctl show`: phải thấy `Powered: yes` và có `LEAdvertisingManager1`. |

Đổi tham số cho service: sửa dòng `ExecStart` trong `~/.config/systemd/user/deck-gamepad.service`, rồi chạy `systemctl --user daemon-reload && systemctl --user restart deck-gamepad`.

## Build (ngay trên Windows, không cần máy Linux)
```powershell
rustup target add x86_64-unknown-linux-musl
cargo test                                                     # test phần HID
cargo build --release --target x86_64-unknown-linux-musl      # file chạy tĩnh cho Deck
```
