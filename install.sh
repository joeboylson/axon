#!/bin/sh
# Installs or updates Axon from the newest release:
#
#   curl -fsSL https://github.com/joeboylson/axon/releases/latest/download/install.sh | sh
#
# AXON_VERSION=v0.15.0 picks another release. AXON_DIR picks the folder. Without
# it, an Axon that's already in your PATH is replaced where it is, and a new one
# goes in ~/.local/bin.
set -eu

fail() {
  echo "axon: $1" >&2
  exit 1
}

case "$(uname -s)-$(uname -m)" in
  Linux-x86_64) target=x86_64-unknown-linux-musl ;;
  Linux-aarch64 | Linux-arm64) target=aarch64-unknown-linux-musl ;;
  Darwin-x86_64) target=x86_64-apple-darwin ;;
  Darwin-arm64) target=aarch64-apple-darwin ;;
  *) fail "there's no ready-made Axon for $(uname -s) $(uname -m)" ;;
esac

releases="https://github.com/joeboylson/axon/releases"
if [ -n "${AXON_DOWNLOADS:-}" ]; then
  from="$AXON_DOWNLOADS" # only for tests
elif [ -n "${AXON_VERSION:-}" ]; then
  from="$releases/download/$AXON_VERSION"
else
  from="$releases/latest/download"
fi

if [ -n "${AXON_DIR:-}" ]; then
  dir="$AXON_DIR"
elif old="$(command -v axon)"; then
  dir="$(dirname "$old")"
else
  dir="$HOME/.local/bin"
fi

checksum() {
  if command -v sha256sum > /dev/null; then
    sha256sum "$1"
  else
    shasum -a 256 "$1"
  fi | cut -d' ' -f1
}

command -v curl > /dev/null || fail "this needs curl"
want="$(curl -fsSL "$from/axon-$target.sha256")" || fail "can't reach $from"
want="${want%% *}"
[ -n "$want" ] || fail "the release has an empty checksum"

if [ -f "$dir/axon" ] && [ "$(checksum "$dir/axon")" = "$want" ]; then
  echo "✔ $dir/axon is already the newest version"
  exit 0
fi

mkdir -p "$dir"
new="$dir/.axon.new.$$"
trap 'rm -f "$new"' EXIT
curl -fsSL "$from/axon-$target" -o "$new" || fail "can't download axon-$target"
[ "$(checksum "$new")" = "$want" ] || fail "the download is damaged, so nothing changed. Try again"
chmod 755 "$new"
version="$("$new" --version)" || fail "the download doesn't run on this computer, so nothing changed"
mv "$new" "$dir/axon"
echo "✔ $version is in $dir"

# `axon update` does the rest by itself.
[ -z "${AXON_UPDATE:-}" ] || exit 0
case ":$PATH:" in
  *":$dir:"*) echo "Now run: axon install" ;;
  *)
    echo "Your shell doesn't look in that folder yet. Add this to its profile, then open a new terminal:"
    echo "  export PATH=\"$dir:\$PATH\""
    echo "After that, run: axon install"
    ;;
esac
