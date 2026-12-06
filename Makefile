.PHONY: dev build test check lint clean help release desktop-entry

DEV_API_BASE ?= http://127.0.0.1:8080

help:
	@echo "make dev       - run against $(DEV_API_BASE)"
	@echo "make build     - build the native Rust/egui app"
	@echo "make test      - run Rust tests"
	@echo "make check     - format-check, test and check the Rust app"
	@echo "make lint      - run cargo clippy"
	@echo "make release V=x.y.z - bump the version, tag and push"
	@echo "make desktop-entry - register the app icon for the window and dock (dev runs)"
	@echo "make clean     - remove Rust build output"

dev:
	PENGUINDB_API_BASE="$(DEV_API_BASE)" cargo run

build:
	env -u PENGUINDB_API_BASE cargo build --release

test:
	cargo test --locked

check:
	cargo fmt -- --check
	cargo test --locked
	cargo check --locked

lint:
	cargo clippy --locked -- -D warnings

clean:
	cargo clean

release:
	@test -n "$(V)" || { echo "Usage: make release V=x.y.z"; exit 1; }
	./scripts/release.sh $(V)

desktop-entry:
	@mkdir -p $(HOME)/.local/share/applications $(HOME)/.local/share/icons/hicolor/256x256/apps
	cp icons/128x128@2x.png $(HOME)/.local/share/icons/hicolor/256x256/apps/penguindb.png
	printf '[Desktop Entry]\nType=Application\nName=PenguinDB\nExec=%s/target/debug/penguindb-desktop\nIcon=penguindb\nStartupWMClass=penguindb-desktop\nCategories=Game;\n' "$(CURDIR)" > $(HOME)/.local/share/applications/penguindb-desktop.desktop
	-update-desktop-database $(HOME)/.local/share/applications
	-gtk-update-icon-cache -f $(HOME)/.local/share/icons/hicolor
	@echo "Done - restart the app."
