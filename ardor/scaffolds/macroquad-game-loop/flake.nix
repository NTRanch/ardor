{
  description = "macroquad-game-loop — A macroquad game loop in the estate core/surface shape (framework-free core, macroquad surface)";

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
        description = "A macroquad game loop in the estate core/surface shape (framework-free core, macroquad surface)";
        format = "macroquad-game-loop/1";
        framework = "macroquad";
        language = "rust";
        license = "Apache-2.0";
        name = "macroquad-game-loop";
        path = ".";
        revision = "0.1.0";
        source = "estate-authored";
        useCase = "game-loop";
      };

      devShells.${system}.default = pkgs.mkShell {
        nativeBuildInputs = [
          pkgs.cargo
          pkgs.rustc
          pkgs.pkg-config
        ];
        buildInputs = [
          pkgs.libGL
          pkgs.xorg.libX11
        ];
      };
    };
}
