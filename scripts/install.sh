#!/usr/bin/env bash
# Installs PR Storyboard on Linux for this user: the command in ~/.local/bin and an entry in the
# app launcher. Run it from the unpacked release.
#
#   ./install.sh
#   ./install.sh --uninstall   (keeps the inbox in ~/.local/share/pr-storyboard)
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
bin_dir="${XDG_BIN_HOME:-$HOME/.local/bin}"
apps="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
desktop="$apps/pr-storyboard.desktop"

refresh() {
    if command -v update-desktop-database > /dev/null; then
        update-desktop-database "$apps" > /dev/null 2>&1 || true
    fi
}

if [[ "${1:-}" == --uninstall ]]; then
    rm -f "$bin_dir/pr-storyboard" "$desktop"
    refresh
    echo "Removed the app. Your inbox was kept."
    exit 0
fi

mkdir -p "$bin_dir" "$apps"
install -m 755 "$here/pr-storyboard" "$bin_dir/pr-storyboard"
cat > "$desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=PR Storyboard
Comment=Review pull requests written by agents
Exec="${bin_dir//%/%%}/pr-storyboard"
Terminal=false
Categories=Development;
DESKTOP
refresh

echo "Installed: $bin_dir/pr-storyboard"
case ":$PATH:" in *":$bin_dir:"*) ;; *) echo "Note: $bin_dir is not on your PATH." ;; esac
