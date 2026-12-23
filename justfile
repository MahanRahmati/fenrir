# Build the workspace in debug mode
build:
	cargo build

# Build the release binary
release:
	cargo build --release

# Run all workspace tests
test:
	cargo test --workspace

# Format the code
fmt:
	cargo fmt --all

# Check formatting without writing changes
fmt-check:
	cargo fmt --all -- --check

# Lint the workspace, failing on warnings
clippy:
	cargo clippy --workspace --all-targets -- -D warnings

# Run the same checks as CI
ci: fmt-check clippy test

# Render TUI snapshots, update saved PNGs, and build before/after diffs
snapshots:
	#!/usr/bin/env bash
	set -euo pipefail
	render_dir="target/snapshot-render"
	saved_dir="fenrir-tui/tests/snapshots"
	diff_dir="$saved_dir/diffs"
	rm -rf "$render_dir" "$diff_dir"
	mkdir -p "$render_dir/png" "$diff_dir" "$saved_dir"
	TZ=UTC cargo run --example render_snapshots -p fenrir-tui -- "$render_dir"
	for svg in "$render_dir"/*.svg; do
		name=$(basename "${svg%.svg}")
		rsvg-convert "$svg" -o "$render_dir/png/$name.png"
	done
	tmp=$(mktemp -d)
	trap 'rm -rf "$tmp"' EXIT
	font=$(fc-match -f '%{file}\n' sans 2>/dev/null | head -n 1 || true)
	font_args=()
	if [ -n "$font" ]; then
		font_args=(-font "$font")
	fi
	background='#080808'
	foreground='#cdd6f4'
	label() {
		magick -size "${width}x40" xc:"$background" "${font_args[@]}" \
			-pointsize 20 -fill "$foreground" -gravity center \
			-annotate +0+0 "$1" "$2"
	}
	added=0
	changed=0
	for image in "$render_dir"/png/*.png; do
		name=$(basename "$image")
		saved="$saved_dir/$name"
		if [ ! -f "$saved" ]; then
			cp "$image" "$saved"
			added=$((added + 1))
			printf 'added %s\n' "$name"
			continue
		fi
		if cmp -s "$image" "$saved"; then
			continue
		fi
		width=$(magick identify -format '%w' "$saved")
		label Before "$tmp/before.png"
		label After "$tmp/after.png"
		magick "$tmp/before.png" "$saved" -append "$tmp/panel_before.png"
		magick "$tmp/after.png" "$image" -append "$tmp/panel_after.png"
		magick "$tmp/panel_before.png" "$tmp/panel_after.png" +append \
			-background "$background" "$diff_dir/$name"
		cp "$image" "$saved"
		changed=$((changed + 1))
		printf 'changed %s\n' "$diff_dir/$name"
	done
	printf '%d added, %d changed\n' "$added" "$changed"

# Show outdated direct dependencies
outdated:
	cargo outdated --workspace --root-deps-only

# Update manifest requirements and lockfile
update *args:
	cargo upgrade {{args}}
	cargo update

# Run fenrir, forwarding extra arguments
run *args:
	cargo run -- {{args}}

# Start the TUI
tui:
	cargo run -- tui

# Run as an HTTP server
serve:
	cargo run -- serve

# Start the GUI
gui:
	cargo run -- gui

# Install the release binary
install:
	cargo install --path . --locked

# Default recipe: build
default: build
