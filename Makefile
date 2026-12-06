.PHONY: dev build test check lint clean help release desktop-entry

help:
	@echo "make dev       - run the native Rust/egui app"
	@echo "make build     - build the native Rust/egui app"
	@echo "make test      - run Rust tests"
	@echo "make check     - format-check, test and check the Rust app"
	@echo "make lint      - run cargo clippy"
	@echo "make release V=x.y.z - bump the version, tag and push"
	@echo "make desktop-entry - register the app icon for the window and dock (dev runs)"
	@echo "make clean     - remove Rust build output"

dev:
	cargo run --manifest-path src-tauri/Cargo.toml

build:
	cargo build --manifest-path src-tauri/Cargo.toml --release

test:
	cargo test --manifest-path src-tauri/Cargo.toml --locked

check:
	cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
	cargo test --manifest-path src-tauri/Cargo.toml --locked
	cargo check --manifest-path src-tauri/Cargo.toml --locked

lint:
	cargo clippy --manifest-path src-tauri/Cargo.toml --locked -- -D warnings

clean:
	cargo clean --manifest-path src-tauri/Cargo.toml

release:
	@test -n "$(V)" || { echo "Usage: make release V=x.y.z"; exit 1; }
	./scripts/release.sh $(V)

desktop-entry:
	@mkdir -p $(HOME)/.local/share/applications $(HOME)/.local/share/icons/hicolor/256x256/apps
	cp src-tauri/icons/128x128@2x.png $(HOME)/.local/share/icons/hicolor/256x256/apps/penguindb.png
	printf '[Desktop Entry]\nType=Application\nName=PenguinDB\nExec=%s/src-tauri/target/debug/penguindb-desktop\nIcon=penguindb\nStartupWMClass=penguindb-desktop\nCategories=Game;\n' "$(CURDIR)" > $(HOME)/.local/share/applications/penguindb-desktop.desktop
	-update-desktop-database $(HOME)/.local/share/applications
	-gtk-update-icon-cache -f $(HOME)/.local/share/icons/hicolor
	@echo "Done - restart the app."
