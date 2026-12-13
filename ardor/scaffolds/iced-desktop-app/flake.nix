{
  description = "iced-desktop-app — An Iced desktop app in the estate core/surface shape (framework-free core, Iced surface)";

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
        description = "An Iced desktop app in the estate core/surface shape (framework-free core, Iced surface)";
        format = "iced-desktop-app/1";
        framework = "iced";
        language = "rust";
        license = "Apache-2.0";
        name = "iced-desktop-app";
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
