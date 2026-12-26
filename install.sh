#!/usr/bin/env bash
# builds the app and puts it among the apps of this user. run it again after every change
set -euo pipefail
cd "$(dirname "$0")"

program_dir="$HOME/.local/lib/wa-iced"
launcher="$HOME/.local/bin/wa-iced"
apps_dir="$HOME/.local/share/applications"
icon="$HOME/.local/share/icons/hicolor/scalable/apps/wa-iced.svg"

cargo build
install -D target/debug/wa-iced "$program_dir/wa-iced"
install -Dm644 assets/wa-iced.svg "$icon"
mkdir -p "$(dirname "$launcher")" "$apps_dir"

# the app opens these while it runs, nixos has them in no common place
if [ ! -e "$program_dir/library" ] && command -v nix > /dev/null; then
    nix build 'nixpkgs#wayland^out' 'nixpkgs#libxkbcommon^out' 'nixpkgs#dbus^lib' \
        --out-link "$program_dir/library"
fi

cat > "$launcher" <<'LAUNCHER'
#!/usr/bin/env bash
program_dir="$HOME/.local/lib/wa-iced"

for library in "$program_dir"/library*/lib; do
    LD_LIBRARY_PATH="$library${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
done

export LD_LIBRARY_PATH
exec "$program_dir/wa-iced" "$@"
LAUNCHER
chmod +x "$launcher"

cat > "$apps_dir/wa-iced.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=wa-iced
GenericName=WhatsApp client
Comment=Unofficial WhatsApp client
Keywords=whatsapp;chat;message;
Exec=$launcher
Icon=$icon
StartupWMClass=wa-iced
Categories=Network;InstantMessaging;
DESKTOP

echo "installed. a running wa-iced shows the change after the next start"
