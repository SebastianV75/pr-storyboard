#!/usr/bin/env bash
# Installs Twoup on Linux for this user: the command in ~/.local/bin and an entry in the
# app launcher. Run it from the unpacked release.
#
#   ./install.sh               (also updates an installed copy)
#   ./install.sh --uninstall   (keeps the inbox in ~/.local/share/twoup)
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
bin_dir="${XDG_BIN_HOME:-$HOME/.local/bin}"
apps="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
desktop="$apps/dev.sebasval.twoup.desktop"
icon="${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor/scalable/apps/dev.sebasval.twoup.svg"

refresh() {
    if command -v update-desktop-database > /dev/null; then
        update-desktop-database "$apps" > /dev/null 2>&1 || true
    fi
}

usage() {
    cat <<'USAGE'
Usage:
  ./install.sh               Install Twoup, or update an installed copy
  ./install.sh --uninstall   Remove the app (keeps the inbox in ~/.local/share/twoup)
  ./install.sh -h, --help    Show this help
USAGE
}

case "$#:${1-}" in
0:) ;;
1:-h | 1:--help)
    usage
    exit 0
    ;;
1:--uninstall)
    rm -f "$bin_dir/twoup" "$desktop" "$icon"
    refresh
    echo "Removed the app. Your inbox was kept."
    exit 0
    ;;
*)
    echo "install.sh: unknown arguments: $*" >&2
    usage >&2
    exit 1
    ;;
esac

if ! "$here/twoup" help > /dev/null; then
    echo "Twoup could not run (see the error above), so nothing was installed. It needs x86_64 Linux with glibc 2.39 or newer." >&2
    exit 1
fi

mkdir -p "$bin_dir" "$apps" "$(dirname "$icon")"
install -m 644 "$here/twoup.svg" "$icon"
install -m 755 "$here/twoup" "$bin_dir/twoup"
cat > "$desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Twoup
Comment=Review pull requests written by agents
Exec="${bin_dir//%/%%}/twoup"
Icon=dev.sebasval.twoup
StartupWMClass=dev.sebasval.twoup
Terminal=false
Categories=Development;
DESKTOP
refresh

echo "Installed: $bin_dir/twoup"
case ":$PATH:" in *":$bin_dir:"*) ;; *)
    echo "Note: $bin_dir is not on your PATH yet, so your terminal won't find twoup."
    echo "Sign out and back in. If that is not enough, add this line to your shell's startup file:"
    echo "  export PATH=\"$bin_dir:\$PATH\""
    ;;
esac
