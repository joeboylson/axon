#!/bin/sh
# Tries install.sh and `axon update` with a pretend release, in a throwaway home
# folder. Needs `cargo build` first.
set -eu
repo="$(cd "$(dirname "$0")/.." && pwd)"
built="$repo/target/debug/axon"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
export HOME="$work/home" AXON_DOWNLOADS="file://$work/release"
mkdir -p "$HOME" "$work/release" "$work/bin"
PATH="$work/bin:/usr/bin:/bin:/usr/sbin:/sbin"

# Stand-ins, so nothing touches the real Claude or background service.
printf '#!/bin/sh\nexit 0\n' > "$work/bin/claude"
printf '#!/bin/sh\nexit 1\n' > "$work/bin/systemctl"
cp "$work/bin/systemctl" "$work/bin/launchctl"
chmod +x "$work"/bin/*

release() { # a program that's the real one plus some bytes at the end
  cp "$built" "$work/new"
  printf '%s' "$1" >> "$work/new"
  # A Mac refuses to run a program that changed after it was signed.
  if [ "$(uname -s)" = Darwin ]; then codesign -f -s - "$work/new" 2> /dev/null || cp "$built" "$work/new"; fi
  for target in x86_64-unknown-linux-musl aarch64-unknown-linux-musl x86_64-apple-darwin aarch64-apple-darwin; do
    cp "$work/new" "$work/release/axon-$target"
    (cd "$work/release" && { sha256sum "axon-$target" 2> /dev/null || shasum -a 256 "axon-$target"; } > "axon-$target.sha256")
  done
  cp "$repo/install.sh" "$work/release/"
}
fail() { echo "FAILED: $1"; exit 1; }
axon="$HOME/.local/bin/axon"

echo "== a first install"
release one
sh "$repo/install.sh"
"$axon" --version
cmp "$axon" "$work/new" || fail "not the release's program"

echo "== nothing newer"
"$axon" update < /dev/null | tee "$work/out"
grep -q "already the newest" "$work/out" || fail "didn't notice"
[ ! -e "$HOME/.axon" ] || fail "ran the setup for nothing"

if [ "$(uname -s)" = Linux ]; then
  echo "== something newer"
  release two
  "$axon" update < /dev/null
  cmp "$axon" "$work/new" || fail "not updated"
  [ -d "$HOME/.axon" ] || fail "didn't run the setup"
  [ -f "$HOME/.local/share/axon/plugin/hooks/hooks.json" ] || fail "no plugin"
fi

echo "== a damaged download changes nothing"
cp "$axon" "$work/before"
for file in "$work"/release/axon-*.sha256; do echo "0000  x" > "$file"; done
if "$axon" update < /dev/null; then fail "accepted it"; fi
cmp "$axon" "$work/before" || fail "replaced it anyway"
[ "$(ls -A "$HOME/.local/bin")" = axon ] || fail "left something behind"

echo "== no release to reach"
rm -r "$work/release"
if sh "$repo/install.sh"; then fail "claimed it worked"; fi
if "$axon" update < /dev/null; then fail "claimed it worked"; fi
echo "all good"
