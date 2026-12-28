{
  pkgs ? import <nixpkgs> { },
}:
pkgs.mkShell {
  nativeBuildInputs = with pkgs.buildPackages; [
    nodejs
    pnpm

    cargo
    rustc
    rustfmt
    clippy
    rust-analyzer
    cargo-audit
  ];
}
