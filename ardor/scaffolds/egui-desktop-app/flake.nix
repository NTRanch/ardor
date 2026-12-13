{
  description = "egui-desktop-app — egui desktop app in the estate core/surface shape";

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
        copyrightHolder = "Nice Thoughts Ranch";
        description = "egui-desktop-app — egui desktop app in the estate core/surface shape";
        format = "egui-desktop-app/1";
        framework = "egui";
        language = "rust";
        license = "Apache-2.0";
        name = "egui-desktop-app";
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
      };
    };
}
