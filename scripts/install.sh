#!/bin/sh
set -eu

cat <<'EOF'
█▄ █ █▀▀ ▀▄▀ █ █ █▀▀   ▄▀█ █▀▀ █▀▀ █▄ █ ▀█▀
█ ▀█ ██▄ █ █ █▄█ ▄▄█ ▄ █▀█ █▄█ ██▄ █ ▀█  █
EOF

script_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
repo_dir=$(CDPATH= cd -- "$script_dir/.." && pwd)
destination=${1:-"${HOME:?HOME must be set}/.local/bin"}
command -v cargo >/dev/null 2>&1 || { echo "cargo is required to build nxa" >&2; exit 1; }
command -v python3 >/dev/null 2>&1 || { echo "python3 is required by nxa-config" >&2; exit 1; }
printf 'Building nxa (release, container support enabled)...\n'
(cd "$repo_dir" && cargo build --release --locked --target-dir "$repo_dir/target" \
    -p nxa-tui -p nxa-server -p nxa-headless \
    --features nxa-tui/container,nxa-server/container --bins)
mkdir -p "$destination"
for binary in nxa-tui nxa-server nxa-headless; do
    install -m 755 "$repo_dir/target/release/$binary" "$destination/$binary"
done
install -m 755 "$script_dir/config.sh" "$destination/nxa-config"
printf 'Installed nxa-tui, nxa-server, nxa-headless and nxa-config to %s\n' "$destination"
printf 'Ensure %s is in your PATH.\n' "$destination"
printf 'Start the TUI with: nxa-tui\n'
