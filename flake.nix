{
  description = "An unofficial, native WhatsApp client";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs =
    { nixpkgs, ... }:
    let
      system = "x86_64-linux";
      # only on the branch "release", there the finished program is downloaded
      release = if builtins.pathExists ./release.json then nixpkgs.lib.importJSON ./release.json else null;
      pkgs = nixpkgs.legacyPackages.${system};
      package = pkgs.callPackage ./package.nix { inherit release; };

      # builds after each change and opens the app again. it stays open while the code is broken,
      # since only a finished build writes the file that the second one waits for
      live = pkgs.writeShellApplication {
        name = "live";
        runtimeInputs = [
          pkgs.mold
          pkgs.watchexec
        ];
        text = ''
          mkdir -p target/live

          # our own code only has to be built fast here
          export CARGO_PROFILE_DEV_OPT_LEVEL=0 CARGO_PROFILE_DEV_DEBUG=0
          # the editor checks the code after each change too, and would lock the usual folder
          export CARGO_TARGET_DIR=target/app
          # not inside of target/live, that would open the app again
          export WHATSUP_PLACE=target/open-chat

          watchexec --quiet --watch src --watch assets --watch Cargo.toml \
            --on-busy-update queue -- "cargo rustc -- -Clink-arg=-fuse-ld=mold && touch target/live/built" &
          builder=$!
          trap 'kill "$builder"' EXIT

          watchexec --quiet --no-vcs-ignore --postpone --restart --watch target/live \
            -- target/app/debug/whatsup-rs
        '';
      };
    in
    {
      packages.${system}.default = package;

      # `nix develop`, then `cargo run`, or `live` to see each change
      devShells.${system}.default = pkgs.mkShell {
        packages = with pkgs; [
          cargo
          rustc
          clippy
          rustfmt
          live
        ];

        LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath package.runtimeLibraries;

        # cargo never deletes old builds
        shellHook = ''
          if [ -d target ]; then
            find target -path '*/incremental/*' -prune -mtime +0 -exec rm -rf {} +

            if [ "$(du -s --block-size=1G target | cut -f1)" -gt 15 ]; then
              cargo clean
            fi
          fi
        '';
      };
    };
}
