{
  description = "tauri-desktop-app — Tauri desktop app in the estate core/surface shape";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/7a0f122f5090cf4c2ade2a13a0e229d4e19ba71f";
  };

  outputs = { self, nixpkgs }:
    let
      system = "x86_64-linux";
      pkgs = nixpkgs.legacyPackages.${system};
    in
    {
      metadata = {
        copyrightHolder = "Qompass AI";
        description = "tauri-desktop-app — Tauri desktop app in the estate core/surface shape";
        format = "tauri-desktop-app/1";
        framework = "tauri";
        language = "rust";
        license = "Apache-2.0";
        name = "tauri-desktop-app";
        path = ".";
        revision = "0.1.0";
        source = "estate-authored";
        useCase = "desktop-app";
      };

      devShells.${system}.default = pkgs.mkShell {
        nativeBuildInputs = [
          pkgs.cargo
          pkgs.rustc
          pkgs.pkg-config
        ];
        buildInputs = [
          pkgs.webkit2gtk_4_1
          pkgs.gtk3
          pkgs.libsoup_3
          pkgs.openssl
          pkgs.librsvg
        ];
      };
    };
}
