{
  description = "rtic-embedded-task — An RTIC embedded app in the estate core/surface shape (framework-free core, RTIC surface)";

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
        description = "An RTIC embedded app in the estate core/surface shape (framework-free core, RTIC surface)";
        format = "rtic-embedded-task/1";
        framework = "rtic";
        language = "rust";
        license = "Apache-2.0";
        name = "rtic-embedded-task";
        path = ".";
        revision = "0.1.0";
        source = "estate-authored";
        useCase = "embedded-task";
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
