{
  pkgs ? import <nixpkgs> { },
}:
pkgs.mkShell {
  nativeBuildInputs = with pkgs.buildPackages; [
    pnpm

    cargo
    rustc
    rustfmt
    clippy
    rust-analyzer
  ];
}
