{
  description = "A native WhatsApp client";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs =
    { nixpkgs, ... }:
    let
      system = "x86_64-linux";
      # only on the branch "release", there the finished program is downloaded
      release = if builtins.pathExists ./release.json then nixpkgs.lib.importJSON ./release.json else null;
      pkgs = nixpkgs.legacyPackages.${system};
      package = pkgs.callPackage ./package.nix { inherit release; };
    in
    {
      packages.${system}.default = package;

      # `nix develop`, then `cargo run`
      devShells.${system}.default = pkgs.mkShell {
        packages = with pkgs; [
          cargo
          rustc
          clippy
          rustfmt
        ];

        LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath package.runtimeLibraries;
      };
    };
}
