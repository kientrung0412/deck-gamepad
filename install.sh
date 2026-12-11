#!/bin/bash
# Cài deck-gamepad lên Steam Deck (Desktop Mode > Konsole, trong thư mục này).
#   bash install.sh              cài + tự chạy mỗi lần bật Deck
#   bash install.sh --uninstall  gỡ
set -euo pipefail
cd "$(dirname "$0")"

BIN="$HOME/.local/bin/deck-gamepad"
UNIT_DIR="$HOME/.config/systemd/user"

if [[ "${1:-}" == "--uninstall" ]]; then
    systemctl --user disable --now deck-gamepad.service 2>/dev/null || true
    rm -f "$BIN" "$UNIT_DIR/deck-gamepad.service"
    systemctl --user daemon-reload
    echo "Đã gỡ deck-gamepad."
    exit 0
fi

mkdir -p "$(dirname "$BIN")" "$UNIT_DIR"
install -m 755 deck-gamepad "$BIN"
install -m 644 deck-gamepad.service "$UNIT_DIR/deck-gamepad.service"
systemctl --user daemon-reload
systemctl --user enable --now deck-gamepad.service

echo "Đã cài và đang chạy."
echo "Trên PC: Settings > Bluetooth & devices > Add device > Bluetooth > \"Steam Deck Gamepad\""
echo "Xem log: journalctl --user -u deck-gamepad -f"
