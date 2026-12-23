#!/bin/sh
# Installs Axon's background service on a Mac and checks that sessions run in it.
# It uses the real home folder, so only run it on a computer that's thrown away.
set -eu
[ "${CI:-}" = true ] || { echo "only for GitHub's computers"; exit 1; }

mkdir -p "$HOME/fake" "$HOME/code"
cat > "$HOME/fake/claude" <<'FAKE'
#!/bin/sh
[ "$1" = plugin ] && exit 0
while :; do sleep 1; done
FAKE
chmod +x "$HOME/fake/claude"
export PATH="$HOME/fake:$HOME/.cargo/bin:$PATH"
echo '{}' > "$HOME/.claude.json"
cargo install --locked --path . --quiet

expect() {
  for _ in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15; do
    if axon list | grep -F "$1"; then return; fi
    sleep 1
  done
  echo "expected: $1"; axon list; cat "$HOME/Library/Logs/axon.log"; exit 1
}

echo "== install, with the background service"
printf 'y\nn\n' | axon install
echo y | axon new site "$HOME/code"
expect "site)  [running]"
/bin/ps -axww -o args= | grep -F -- "--name [axon:$(hostname -s)] site" | grep -v grep

echo "== off and on"
axon off site < /dev/null
expect "site)  [off]"
axon on site
expect "site)  [running]"

echo "== installing again restarts it"
before=$(pgrep -x axon)
axon install < /dev/null
expect "site)  [running]"
test "$before" != "$(pgrep -x axon)"

echo "== and so does an install with other settings"
PATH="$PATH:/opt/other" axon install < /dev/null
expect "site)  [running]"
grep -q /opt/other "$HOME/Library/LaunchAgents/dev.axon.agent.plist"

echo "== an install inside a session only restarts it"
before=$(pgrep -x axon)
AXON_PROJECT=site PATH="$PATH:/opt/third" axon install < /dev/null
expect "site)  [running]"
test "$before" != "$(pgrep -x axon)"
if grep -q /opt/third "$HOME/Library/LaunchAgents/dev.axon.agent.plist"; then
  echo "it changed the settings"; exit 1
fi
echo "all good"
