# ascii-dotfiles

A grayscale, text-only Hyprland desktop inspired by ASCII web design, with an
animated penguin made of characters.

![Desktop](screenshot.png)

| Folder | What it is |
|---|---|
| `hypr/` | Hyprland, lock screen (`hyprlock`) and idle timer (`hypridle`) |
| `kitty/` | Terminal with a frosted glass background |
| `swaync/` | Notifications and control center (`Super + N`) |
| `dunst/` | Glass notifications for the experimental control center |
| `bin/` | `control-center`: opens the panel and switches between the two. `overview`: opens the workspace overview |
| `overview/` | Settings for the workspace overview (`Super + Tab`), based on [quickshell-overview](https://github.com/Shanu-Kumawat/quickshell-overview). Only runs while open |
| `sddm/` | Matching login screen (optional) |
| `waybar/` | Bar with `[01] [02]` workspaces, clock, and CPU, GPU, RAM, volume, battery and network icons |
| `wofi/` | App launcher style |
| `penguin/` | The animated penguin, written in Rust (about 8 MB of RAM) |
| `widgets/` | Glass clock, calendar and system widgets, in Rust (about 5 MB of RAM). Also an experimental control center (about 10 MB, only while open): try it with `control-center use ascii`, go back with `control-center use swaync` |

## Install

Needs Arch Linux and Hyprland 0.55 or newer (Lua config).

```bash
sudo pacman -S --needed hyprland kitty wofi waybar ttf-jetbrains-mono \
    pipewire-pulse wireplumber rust \
    hyprlock hypridle swaync dunst quickshell polkit-kde-agent noto-fonts-emoji ttf-nerd-fonts-symbols-mono
git clone https://github.com/crxsx0/ascii-dotfiles.git ~/ascii-dotfiles
~/ascii-dotfiles/install.sh
```

The installer links the files into `~/.config`, so editing the repo edits the
desktop. Anything already there is moved to `~/.config/ascii-backup`.

For the login screen (needs SDDM with Qt 6):

```bash
sudo ~/ascii-dotfiles/sddm/install.sh
```

## Customize

- **Penguin:** edit `penguin/penguin.conf` (motion, position, colors) or
  `penguin/penguin.txt` (the drawing). Changes apply on save.
  It fits itself to the screen, slows down on battery and stops behind
  fullscreen windows.
- **Glass:** `background_opacity` in `kitty/kitty.conf` sets how clear it is, and
  `decoration.blur` in `hypr/hyprland.lua` how frosted. On a slow GPU use
  `passes = 1`, or `enabled = false` to turn it off.
- **Workspace overview:** edit `overview/config.json` and `overview/colors.qml`.
- **Moon:** same idea, in `penguin/moon.conf` and `penguin/moon.txt`. Any other
  drawing works too: add `name.txt` and `name.conf`, then run `penguin name`.
- **Widgets:** edit `widgets/widgets.conf` to move, hide or tint them. `Super + D`
  shows the desktop.
- **Bar:** the palette is at the top of `waybar/style.css`.
- **Windows:** gaps, borders and shortcuts are in `hypr/hyprland.lua`.

## Credits

The penguin was traced from a reference image whose author I haven't identified.
If it's yours, please open an issue and I'll credit you.
