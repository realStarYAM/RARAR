#!/bin/sh
# Compile le moteur Rust pour Apple Silicon. Appelé par Xcode, ou à la main.
set -eu
cd "$(dirname "$0")/../../engine"
# Xcode ne lit pas le profil du shell, d'où ces chemins explicites : rustup.rs, puis Homebrew,
# qui range rustup à part (c'est le cas sur les machines de GitHub Actions).
PATH="$HOME/.cargo/bin:/opt/homebrew/opt/rustup/bin:/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin"
command -v cargo >/dev/null 2>&1 || { echo "error: Rust est nécessaire : https://rustup.rs"; exit 1; }
# Environnement neuf : les réglages qu'Xcode exporte pour Swift casseraient les dépendances en C.
# `remap-path-prefix` évite d'inscrire le nom de l'utilisateur du Mac dans l'app distribuée.
exec env -i HOME="$HOME" PATH="$PATH" TMPDIR="${TMPDIR:-/tmp}" \
    ${DEVELOPER_DIR:+DEVELOPER_DIR="$DEVELOPER_DIR"} \
    MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-27.0}" \
    RUSTFLAGS="--remap-path-prefix=$HOME=/build" \
    cargo build --release --locked -p rarar-ffi --target aarch64-apple-darwin
