{
  description = "Arrange the furniture you own in the apartment you want";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { nixpkgs, ... }:
    let
      systems = [ "x86_64-linux" "aarch64-linux" "x86_64-darwin" "aarch64-darwin" ];
      forAll = f: nixpkgs.lib.genAttrs systems (s: f nixpkgs.legacyPackages.${s});
    in
    {
      devShells = forAll (pkgs: {
        default = pkgs.mkShell {
          packages = with pkgs; [
            binaryen
            cargo
            clippy
            ffmpeg
            just
            lld
            rust-analyzer
            rustc
            rustfmt
            trunk
            uv
            wasm-bindgen-cli
          ] ++ lib.optionals stdenv.hostPlatform.isLinux [ chromium ];
        };
      });
    };
}
