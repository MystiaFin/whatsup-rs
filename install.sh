#!/usr/bin/env bash
# builds the app and puts it among the apps of this user. run it again after every change
set -euo pipefail
cd "$(dirname "$0")"

program_dir="$HOME/.local/lib/whatsup-rs"
launcher="$HOME/.local/bin/whatsup-rs"
apps_dir="$HOME/.local/share/applications"
icon="$HOME/.local/share/icons/hicolor/scalable/apps/whatsup-rs.svg"

cargo build
install -D target/debug/whatsup-rs "$program_dir/whatsup-rs"
install -Dm644 assets/whatsup-rs.svg "$icon"
mkdir -p "$(dirname "$launcher")" "$apps_dir"

# the app opens these while it runs, nixos has them in no common place
if [ ! -e "$program_dir/library" ] && command -v nix > /dev/null; then
    nix build 'nixpkgs#wayland^out' 'nixpkgs#libxkbcommon^out' 'nixpkgs#dbus^lib' \
        --out-link "$program_dir/library"
fi

cat > "$launcher" <<'LAUNCHER'
#!/usr/bin/env bash
program_dir="$HOME/.local/lib/whatsup-rs"

for library in "$program_dir"/library*/lib; do
    LD_LIBRARY_PATH="$library${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
done

export LD_LIBRARY_PATH
exec "$program_dir/whatsup-rs" "$@"
LAUNCHER
chmod +x "$launcher"

cat > "$apps_dir/whatsup-rs.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=whatsup-rs
GenericName=WhatsApp client
Comment=Unofficial WhatsApp client
Keywords=whatsapp;chat;message;
Exec=$launcher
Icon=$icon
StartupWMClass=whatsup-rs
Categories=Network;InstantMessaging;
DESKTOP

echo "installed. a running whatsup-rs shows the change after the next start"
