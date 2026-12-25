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
  pname = "wa-iced";
  version = "0.1.0";

  src = lib.cleanSource ./.;
  cargoLock.lockFile = ./Cargo.lock;

  nativeBuildInputs = [
    makeWrapper
    copyDesktopItems
  ];

  desktopItems = [
    (makeDesktopItem {
      name = "wa-iced";
      desktopName = "wa-iced";
      comment = "Unofficial WhatsApp client";
      exec = "wa-iced";
      categories = [
        "Network"
        "InstantMessaging"
      ];
    })
  ];

  postFixup = ''
    wrapProgram $out/bin/wa-iced \
      --prefix LD_LIBRARY_PATH : ${lib.makeLibraryPath runtimeLibraries} \
      --suffix PATH : ${lib.makeBinPath [ xdg-utils ]}
  '';

  meta.mainProgram = "wa-iced";
}
