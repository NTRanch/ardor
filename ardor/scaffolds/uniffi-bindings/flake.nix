{
  description = "uniffi-bindings — UniFFI bindings in the estate core/surface shape (framework-free core, UniFFI surface)";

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
        description = "uniffi-bindings — UniFFI bindings in the estate core/surface shape (framework-free core, UniFFI surface)";
        format = "uniffi-bindings/1";
        framework = "uniffi";
        language = "rust";
        license = "Apache-2.0";
        name = "uniffi-bindings";
        path = ".";
        revision = "0.1.0";
        source = "estate-authored";
        useCase = "bindings";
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
