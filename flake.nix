{
  description = "A native WhatsApp client";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs =
    { nixpkgs, ... }:
    let
      system = "x86_64-linux";
      package = nixpkgs.legacyPackages.${system}.callPackage ./package.nix { };
    in
    {
      packages.${system}.default = package;
    };
}
