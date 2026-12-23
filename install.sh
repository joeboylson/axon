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
old="$("$dir/axon" --version 2> /dev/null || true)"
mv "$new" "$dir/axon"
if [ -n "$old" ] && [ "$old" != "$version" ]; then
  echo "✔ updated $old to ${version#axon }"
  echo "  What's new: $releases/tag/v${version#axon }"
else
  echo "✔ $version is in $dir"
fi

# `axon update` does the rest by itself.
[ -z "${AXON_UPDATE:-}" ] || exit 0

# This script came in through a pipe, so ask questions on the terminal itself.
ask() { # question; Enter means yes
  printf '%s [Y/n] ' "$1" > /dev/tty
  read -r answer < /dev/tty || answer=n
  case "$answer" in "" | [Yy]*) return 0 ;; *) return 1 ;; esac
}
person=""
if [ -t 1 ] && (: < /dev/tty) 2> /dev/null; then person=yes; fi

case ":$PATH:" in
  *":$dir:"*) ;;
  *)
    export PATH="$dir:$PATH"
    line="export PATH=\"$dir:\$PATH\""
    case "$(basename "${SHELL:-}")" in
      zsh) profile="${ZDOTDIR:-$HOME}/.zshrc" ;;
      bash) if [ "$(uname -s)" = Darwin ]; then profile="$HOME/.bash_profile"; else profile="$HOME/.bashrc"; fi ;;
      *) profile="" ;;
    esac
    if [ -n "$person" ] && [ -n "$profile" ] && ask "Your shell can't find programs in $dir yet. Fix that in $profile?"; then
      printf '\n# Added by Axon\n%s\n' "$line" >> "$profile"
      echo "✔ done. It works in every new terminal"
    else
      echo "Your shell doesn't look in that folder yet. Add this to its profile, then open a new terminal:"
      echo "  $line"
    fi
    ;;
esac

if [ -n "$person" ]; then
  echo
  exec "$dir/axon" install < /dev/tty
fi
echo "Next, run: axon install"
