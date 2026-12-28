# ascii-dotfiles

A grayscale Hyprland desktop inspired by ASCII web design, with an
animated penguin made of characters.

![Desktop](screenshot.png)

| Folder | What it is |
|---|---|
| `hypr/` | Hyprland, lock screen (`hyprlock`) and idle timer (`hypridle`) |
| `kitty/` | Terminal with a frosted glass background |
| `swaync/` | Notifications and control center (`Super + N`) |
| `dunst/` | Glass notifications for the experimental control center |
| `bin/` | `control-center`: opens the panel and switches between the two. `overview`: opens the workspace overview. `ascii-profile`: switches profiles. `ascii-setup`: the setup panel |
| `profiles/` | What changes between `lite`, `balanced` and `glass` |
| `overview/` | Settings for the workspace overview (`Super + Tab`), based on [quickshell-overview](https://github.com/Shanu-Kumawat/quickshell-overview). Only runs while open |
| `sddm/` | Matching login screen (optional) |
| `waybar/` | Bar with the workspaces in use (`[+]` or `Super + W` opens another), clock, and CPU, GPU, RAM, volume, battery and network icons |
| `vicinae/` | App launcher in `balanced` and `glass` (`Super + R`): settings and colors |
| `fuzzel/` | Menus, and app launcher in `lite` or without Vicinae |
| `kde/` | Gray colors for Dolphin and other KDE apps |
| `penguin/` | The animated penguin, written in Rust (about 8 MB of RAM) |
| `widgets/` | Glass clock, calendar and system widgets, in Rust (about 5 MB of RAM). Also an experimental control center (about 10 MB, only while open): try it with `control-center use ascii`, go back with `control-center use swaync` |

## Profiles

`Super + O` switches the whole desktop, or run `ascii-profile lite|balanced|glass`.
The installer picks one from your RAM, CPU and GPU; `ascii-profile auto` does it again.

| | `lite` | `balanced` | `glass` |
|---|---|---|---|
| For | Old or low-end PCs | Integrated graphics | Dedicated GPU |
| Corners | Square | Square | Rounded |
| Blur | Off | On | Stronger, also on the bar |
| Animations | Off | On | On |
| Shadows | Off | Off | On |
| Penguin | 4 fps | 12 fps | 15 fps |
| Moon | Off | On | On |
| Notifications | dunst and `ascii-control` | SwayNC | SwayNC |
| Launcher | fuzzel | Vicinae | Vicinae |

Vicinae is optional; without it, fuzzel opens instead. Telemetry, update checks and favicon downloads are off, and its
clipboard history is erased at every start. It stays in memory, and one of its parts can read the
keyboard to expand snippets (off unless you
choose "text snippets").

To change one, edit its files in `profiles/` and select it again. To add your own,
copy a folder and run `ascii-profile` with its name.

## Install

Needs Arch Linux and Hyprland 0.55 or newer (Lua config).

```bash
sudo pacman -S --needed git
git clone https://github.com/crxsx0/ascii-dotfiles.git ~/ascii-dotfiles
~/ascii-dotfiles/install.sh
```

A panel opens in the terminal to choose the profile, launcher, notifications, widgets and
optional parts. It lists what is missing, and nothing changes until you press Enter.
Open it again at any time with:

```bash
ascii-setup
```

Choices are saved in `~/.config/ascii-settings`, not in the repo, and win over the profile.
To install without questions, use `install.sh --no-panel`; packages are then up to you
(`install.sh --missing` lists them).

The files are linked into `~/.config`, so editing the repo edits the desktop. Anything
already there is moved to `~/.config/ascii-backup`.

AI quotas come from [waybar-ascii-quota](https://github.com/crxsx0/waybar-ascii-quota).
Vicinae comes from the AUR and needs `yay` or `paru`.

The login screen (needs SDDM with Qt 6) is in the panel, or:

```bash
sudo ~/ascii-dotfiles/sddm/install.sh
```

## Customize

- **Penguin:** edit `penguin/penguin.conf` (motion, position, colors) or
  `penguin/penguin.txt` (the drawing). Changes apply on save.
  It fits itself to the screen, slows down on battery and stops behind
  fullscreen windows.
- **Glass, corners and speed:** they depend on the profile, in `profiles/<name>/`.
- **Workspace overview:** edit `overview.json` in each profile, and `overview/colors.qml`.
- **Moon:** same idea, in `penguin/moon.conf` and `penguin/moon.txt`. Any other
  drawing works too: add `name.txt` and `name.conf`, then run `penguin name`.
- **Widgets:** edit `widgets/widgets.conf` to move, hide or tint them. `Super + D`
  shows the desktop.
- **Bar:** the palette is at the top of `waybar/style.css`.
- **Windows:** borders and shortcuts are in `hypr/hyprland.lua`.

## Credits

The penguin was traced from a reference image whose author I haven't identified.
If it's yours, please open an issue and I'll credit you.
