#!/usr/bin/env bash
# Links these dotfiles into ~/.config and builds the penguin and the widgets.
# Existing files are moved to ~/.config/ascii-backup/<date> first.
set -euo pipefail

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
config="${XDG_CONFIG_HOME:-$HOME/.config}"
backup="$config/ascii-backup/$(date +%Y%m%d-%H%M%S)"

files=(
    hypr/hyprland.lua
    hypr/hyprlock.conf
    hypr/hypridle.conf
    hypr/lock.png
    waybar/config.jsonc
    waybar/style.css
    waybar/gpu.sh
    wofi/style.css
    kitty/kitty.conf
    dunst/dunstrc
    swaync/config.json
    swaync/style.css
    penguin/penguin.conf
    penguin/penguin.txt
    penguin/moon.conf
    penguin/moon.txt
    widgets/widgets.conf
)

export PATH="$HOME/.cargo/bin:$PATH"
if ! command -v cargo >/dev/null; then
    echo "cargo not found. Install it with: sudo pacman -S rust" >&2
    exit 1
fi

cargo build --release --locked --manifest-path "$repo/penguin/Cargo.toml"
cargo build --release --locked --manifest-path "$repo/widgets/Cargo.toml"
install -Dm755 "$repo/penguin/target/release/penguin" "$HOME/.local/bin/penguin"
install -Dm755 "$repo/widgets/target/release/ascii-widgets" "$HOME/.local/bin/ascii-widgets"
install -Dm755 "$repo/widgets/target/release/ascii-control" "$HOME/.local/bin/ascii-control"

install -Dm755 "$repo/bin/control-center" "$HOME/.local/bin/control-center"

for file in "${files[@]}"; do
    target="$config/$file"
    [[ "$(readlink -f "$target")" == "$repo/$file" ]] && continue
    if [[ -e "$target" || -L "$target" ]]; then
        mkdir -p "$(dirname "$backup/$file")"
        mv "$target" "$backup/$file"
        echo "backed up $target"
    fi
    mkdir -p "$(dirname "$target")"
    ln -s "$repo/$file" "$target"
    echo "linked $target"
done

echo "Done. Log out and back in to start everything."
