#!/usr/bin/env bash
# Links these dotfiles into ~/.config and builds the penguin and the widgets.
# Existing files are moved to ~/.config/ascii-backup/<date> first.
#
#   ./install.sh           everything but the optional parts
#   ./install.sh --quota   also the AI quota module for the bar (waybar-ascii-quota)
set -euo pipefail

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
config="${XDG_CONFIG_HOME:-$HOME/.config}"
backup="$config/ascii-backup/$(date +%Y%m%d-%H%M%S)"

quota=no
for option in "$@"; do
    case $option in
        --quota) quota=yes ;;
        *) echo "Unknown option: $option. Use: ./install.sh [--quota]" >&2; exit 2 ;;
    esac
done

overview_version=4fc131d7eedb594cf9b4c2a081e65b82a036751f

files=(
    hypr/hyprland.lua
    hypr/hyprlock.conf
    hypr/hypridle.conf
    waybar/config.jsonc
    waybar/style.css
    waybar/gpu.sh
    fuzzel/fuzzel.ini
    vicinae/ascii.jsonc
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
install -Dm755 "$repo/bin/launcher" "$HOME/.local/bin/launcher"
install -Dm755 "$repo/bin/overview" "$HOME/.local/bin/overview"
install -Dm755 "$repo/bin/ascii-profile" "$HOME/.local/bin/ascii-profile"

mkdir -p "$config"
# First install: pick the profile that suits this machine
[[ -e "$config/ascii-profile/session" ]] || "$repo/bin/ascii-profile" link "$("$repo/bin/ascii-profile" detect)"

# Workspace overview: nothing to compile, just a pinned version of its files
overview="$config/quickshell/overview"
[[ -d "$overview/.git" ]] || git clone -q https://github.com/Shanu-Kumawat/quickshell-overview "$overview"
git -C "$overview" cat-file -e "$overview_version" 2>/dev/null || git -C "$overview" fetch -q
git -C "$overview" checkout -q "$overview_version"
cp "$repo/overview/once.qml" "$overview/once.qml"
ln -sfn "$config/ascii-profile/overview.json" "$overview/config.json"
mkdir -p "$config/dunst/dunstrc.d"
ln -sfn "$config/ascii-profile/dunst.conf" "$config/dunst/dunstrc.d/50-profile.conf"
ln -sfn "$repo/overview/wallpaper.png" "$overview/wallpaper.png"
ln -sfn "$repo/overview/colors.qml" "$overview/common/Appearance.colors.qml"

# Vicinae writes to settings.json, so that one is not linked: it only imports ours
themes="${XDG_DATA_HOME:-$HOME/.local/share}/vicinae/themes"
mkdir -p "$config/vicinae" "$themes"
ln -sfn "$repo/vicinae/ascii.toml" "$themes/ascii.toml"
ln -sfn "$config/ascii-profile/vicinae.jsonc" "$config/vicinae/profile.jsonc"
[[ -e "$config/vicinae/settings.json" ]] ||
    printf '{\n\t"imports": ["ascii.jsonc", "profile.jsonc"]\n}\n' >"$config/vicinae/settings.json"

# Gray theme for KDE apps. Only these keys change; the rest of kdeglobals stays
if command -v kwriteconfig6 >/dev/null; then
    schemes="${XDG_DATA_HOME:-$HOME/.local/share}/color-schemes"
    mkdir -p "$schemes"
    ln -sfn "$repo/kde/Ascii.colors" "$schemes/Ascii.colors"
    kwriteconfig6 --file kdeglobals --group UiSettings --key ColorScheme Ascii
    kwriteconfig6 --file kdeglobals --group General --key AccentColor 180,180,180
    kwriteconfig6 --file kdeglobals --group Icons --key Theme breeze-dark
    kwriteconfig6 --file kdeglobals --group KDE --key widgetStyle Fusion
fi

# Optional: AI quota module. An existing install is left as it is
if [[ $quota == yes && ! -x "$HOME/.local/bin/ascii-quota" ]]; then
    quota_dir="$HOME/waybar-ascii-quota"
    fonts="${XDG_DATA_HOME:-$HOME/.local/share}/fonts"
    [[ -d "$quota_dir/.git" ]] || git clone -q https://github.com/crxsx0/waybar-ascii-quota.git "$quota_dir"
    mkdir -p "$fonts"
    ln -sfn "$quota_dir/bin/ascii-quota" "$HOME/.local/bin/ascii-quota"
    ln -sfn "$quota_dir/icons/icons.otf" "$fonts/ascii-quota-icons.otf"
    fc-cache "$fonts"
    echo "installed ascii-quota in $quota_dir"
fi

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

echo "Profile: $("$repo/bin/ascii-profile" current). Change it with Super + O or ascii-profile lite|balanced|glass"
echo "Done. Log out and back in to start everything."
