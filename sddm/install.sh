#!/usr/bin/env bash
# Installs the login screen theme system-wide. Run with sudo.
# Undo: sudo rm -r /usr/share/sddm/themes/ascii /etc/sddm.conf.d/ascii.conf
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
install -Dm644 -t /usr/share/sddm/themes/ascii "$here"/ascii/*
install -Dm644 "$here/ascii.conf" /etc/sddm.conf.d/ascii.conf
echo "Login theme installed. You'll see it next time you log out."
