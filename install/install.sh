#!/bin/sh
# Installs the harness TUI (f7h) for Linux.
#   sh install.sh
#   curl -fsSL https://github.com/fhrk-78/harness/releases/latest/download/install.sh | sh
#
# HARNESS_RELEASE_URL overrides the release download base URL,
# HARNESS_BIN_DIR overrides ~/.local/bin, HARNESS_APP_DIR overrides ~/.local/share/harness.
set -eu

REPO="fhrk-78/harness"
ASSET="fhrk78-harness-tui-linux.tar.gz"
BASE_URL="${HARNESS_RELEASE_URL:-https://github.com/$REPO/releases/latest/download}"
URL="$BASE_URL/$ASSET"
APP_DIR="${HARNESS_APP_DIR:-$HOME/.local/share/harness}"
BIN_DIR="${HARNESS_BIN_DIR:-$HOME/.local/bin}"

case "$(uname -m)" in
x86_64 | amd64) ;;
*)
  echo "Unsupported architecture: $(uname -m) (only x86_64 is built)" >&2
  exit 1
  ;;
esac

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

if command -v curl >/dev/null 2>&1; then
  echo "Downloading $URL"
  curl -fsSL "$URL" -o "$tmp/$ASSET"
elif command -v wget >/dev/null 2>&1; then
  echo "Downloading $URL"
  wget -qO "$tmp/$ASSET" "$URL"
else
  echo "curl or wget is required" >&2
  exit 1
fi

tar -xzf "$tmp/$ASSET" -C "$tmp"
src="$tmp/fhrk78-harness"
if [ ! -f "$src/f7h" ]; then
  echo "f7h was not found in $ASSET" >&2
  exit 1
fi

mkdir -p "$APP_DIR" "$BIN_DIR"
rm -rf "$APP_DIR/f7h" "$APP_DIR/nsh"
cp -R "$src/." "$APP_DIR/"
chmod +x "$APP_DIR/f7h"
ln -sf "$APP_DIR/f7h" "$BIN_DIR/f7h"

# Add ~/.local/bin to PATH in the shell's start-up files.
if [ "$BIN_DIR" = "$HOME/.local/bin" ]; then
  line='export PATH="$HOME/.local/bin:$PATH"'
  marker='$HOME/.local/bin'
else
  line="export PATH=\"$BIN_DIR:\$PATH\""
  marker="$BIN_DIR"
fi
updated=0
for rc in "$HOME/.bashrc" "$HOME/.bash_profile" "$HOME/.zshrc" "$HOME/.profile"; do
  [ -f "$rc" ] || continue
  updated=1
  if ! grep -qsF "$marker" "$rc"; then
    printf '\n# Added by harness installer\n%s\n' "$line" >>"$rc"
  fi
done
if [ "$updated" -eq 0 ]; then
  printf '# Added by harness installer\n%s\n' "$line" >>"$HOME/.profile"
fi

echo "Installed f7h to $BIN_DIR/f7h (app in $APP_DIR)"
echo 'Open a new terminal (or run: export PATH="$HOME/.local/bin:$PATH") and run: f7h'
