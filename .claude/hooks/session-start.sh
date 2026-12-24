#!/usr/bin/env bash
# Prépare une session Claude Code dans le cloud : dépendances système de Bevy/cpal/midir, outils cargo.
# Sans effet en local (on suppose la machine déjà équipée).
set -euo pipefail

if [ "${CLAUDE_CODE_REMOTE:-}" != "true" ]; then
  exit 0
fi

need=()
for pkg in libasound2-dev libudev-dev libxkbcommon-dev libwayland-dev pkg-config; do
  dpkg -s "$pkg" >/dev/null 2>&1 || need+=("$pkg")
done

if [ ${#need[@]} -gt 0 ]; then
  SUDO=""
  [ "$(id -u)" -ne 0 ] && SUDO="sudo"
  $SUDO apt-get update -qq >/dev/null
  DEBIAN_FRONTEND=noninteractive $SUDO apt-get install -y -qq "${need[@]}" >/dev/null
fi

# L'image cloud peut embarquer un « stable » plus vieux que le `rust-version` du Cargo.toml : rien ne compile alors.
if command -v rustup >/dev/null 2>&1; then
  rustup update stable --no-self-update >/dev/null 2>&1 || echo "AVERTISSEMENT : mise à jour de Rust impossible" >&2
  rustup component add rustfmt clippy >/dev/null 2>&1 || true
fi

# Outils des contrôles (CLAUDE.md §4), en binaires précompilés : les compiler prendrait de longues minutes.
bin="${CARGO_HOME:-$HOME/.cargo}/bin"
if ! command -v cargo-nextest >/dev/null 2>&1; then
  curl -sSfL https://get.nexte.st/latest/linux | tar zxf - -C "$bin" || echo "AVERTISSEMENT : nextest absent" >&2
fi
if ! command -v cargo-deny >/dev/null 2>&1; then
  v=0.22.3
  tmp=$(mktemp -d)
  curl -sSfL "https://github.com/EmbarkStudios/cargo-deny/releases/download/$v/cargo-deny-$v-x86_64-unknown-linux-musl.tar.gz" \
    | tar zxf - -C "$tmp" && cp "$tmp"/*/cargo-deny "$bin"/ || echo "AVERTISSEMENT : cargo-deny absent" >&2
  rm -rf "$tmp"
fi

# Dossier de compilation partagé entre les worktrees des agents : un seul exemplaire de Bevy sur le disque.
# Le disque d'une session cloud est limité ; sans cela, chaque worktree recompile Bevy dans son propre target.
if [ -n "${CLAUDE_ENV_FILE:-}" ]; then
  echo "export CARGO_TARGET_DIR=\"${CLAUDE_PROJECT_DIR:-$PWD}/target\"" >> "$CLAUDE_ENV_FILE"
fi

# Précharge les dépendances pour que la première compilation de l'agent soit plus courte.
if [ -f "${CLAUDE_PROJECT_DIR:-.}/Cargo.toml" ]; then
  (cd "${CLAUDE_PROJECT_DIR:-.}" && cargo fetch --locked >/dev/null 2>&1 || cargo fetch >/dev/null 2>&1 || true)
fi

echo "session cyber-funk prête : dépendances système et toolchain vérifiées"
