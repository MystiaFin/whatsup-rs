{
  lib,
  rustPlatform,
  makeWrapper,
  makeDesktopItem,
  copyDesktopItems,
  wayland,
  libxkbcommon,
  dbus,
  xdg-utils,
}:

let
  # opened while running, so nix cannot find them on its own. winit needs the first two,
  # the window for choosing a file needs dbus
  runtimeLibraries = [
    wayland
    libxkbcommon
    dbus
  ];
in
rustPlatform.buildRustPackage {
  pname = "whatsup-rs";
  version = "0.1.0";

  src = lib.cleanSource ./.;
  cargoLock.lockFile = ./Cargo.lock;

  nativeBuildInputs = [
    makeWrapper
    copyDesktopItems
  ];

  desktopItems = [
    (makeDesktopItem {
      name = "whatsup-rs";
      desktopName = "whatsup-rs";
      comment = "Unofficial WhatsApp client";
      exec = "whatsup-rs";
      icon = "whatsup-rs";
      categories = [
        "Network"
        "InstantMessaging"
      ];
    })
  ];

  postInstall = ''
    install -Dm644 assets/whatsup-rs.svg -t $out/share/icons/hicolor/scalable/apps
  '';

  postFixup = ''
    wrapProgram $out/bin/whatsup-rs \
      --prefix LD_LIBRARY_PATH : ${lib.makeLibraryPath runtimeLibraries} \
      --suffix PATH : ${lib.makeBinPath [ xdg-utils ]}
  '';

  meta.mainProgram = "whatsup-rs";
}
