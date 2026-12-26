{
  lib,
  stdenv,
  runCommand,
  fetchurl,
  rustPlatform,
  autoPatchelfHook,
  makeWrapper,
  makeDesktopItem,
  wayland,
  libxkbcommon,
  dbus,
  mpv-unwrapped,
  xdg-utils,
  # version, url and hash of a finished program. without it, everything is compiled here
  release ? null,
}:

let
  # opened while running, so nix cannot find them on its own. winit needs the first two,
  # the window for choosing a file needs dbus, and videos need mpv
  runtimeLibraries = [
    wayland
    libxkbcommon
    dbus
    mpv-unwrapped
  ];

  compiled = rustPlatform.buildRustPackage {
    pname = "whatsup-rs-program";
    inherit ((lib.importTOML ./Cargo.toml).package) version;

    src = lib.cleanSource ./.;
    cargoLock.lockFile = ./Cargo.lock;

    # the tests play a video
    preCheck = "export LD_LIBRARY_PATH=${lib.makeLibraryPath [ mpv-unwrapped ]}";
  };

  downloaded = stdenv.mkDerivation {
    pname = "whatsup-rs-program";
    inherit (release) version;

    src = fetchurl { inherit (release) url hash; };
    sourceRoot = ".";

    nativeBuildInputs = [ autoPatchelfHook ];
    buildInputs = [ stdenv.cc.cc.lib ];

    installPhase = ''
      install -D whatsup-rs $out/bin/whatsup-rs
    '';
  };

  program = if release == null then compiled else downloaded;

  desktopItem = makeDesktopItem {
    name = "whatsup-rs";
    desktopName = "whatsup-rs";
    comment = "Unofficial WhatsApp client";
    exec = "whatsup-rs";
    icon = "whatsup-rs";
    categories = [
      "Network"
      "InstantMessaging"
    ];
  };
in
runCommand "whatsup-rs-${program.version}"
  {
    nativeBuildInputs = [ makeWrapper ];
    meta.mainProgram = "whatsup-rs";
    # for the development shell
    passthru = { inherit runtimeLibraries; };
  }
  ''
    install -Dm644 ${desktopItem}/share/applications/* -t $out/share/applications
    install -Dm644 ${./assets/whatsup-rs.svg} $out/share/icons/hicolor/scalable/apps/whatsup-rs.svg

    makeWrapper ${program}/bin/whatsup-rs $out/bin/whatsup-rs \
      --prefix LD_LIBRARY_PATH : ${lib.makeLibraryPath runtimeLibraries} \
      --suffix PATH : ${lib.makeBinPath [ xdg-utils ]}
  ''
