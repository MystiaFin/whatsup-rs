{
  lib,
  rustPlatform,
  makeWrapper,
  makeDesktopItem,
  copyDesktopItems,
  wayland,
  libxkbcommon,
  vulkan-loader,
  libGL,
  xorg,
}:

let
  # winit and wgpu open these while running, so nix cannot find them on its own
  runtimeLibraries = [
    wayland
    libxkbcommon
    vulkan-loader
    libGL
    xorg.libX11
    xorg.libXcursor
    xorg.libXi
    xorg.libXrandr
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
      --prefix LD_LIBRARY_PATH : ${lib.makeLibraryPath runtimeLibraries}
  '';

  meta.mainProgram = "wa-iced";
}
