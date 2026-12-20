{
  description = "gpui-dual-app — GPUI desktop app with a full ratatui TUI build over one framework-free core";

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
        description = "gpui-dual-app — GPUI desktop app with a full ratatui TUI build over one framework-free core";
        format = "gpui-dual-app/1";
        framework = "gpui";
        language = "rust";
        license = "Apache-2.0";
        name = "gpui-dual-app";
        path = ".";
        revision = "0.1.0";
        source = "estate-authored";
        useCase = "dual-app";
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
