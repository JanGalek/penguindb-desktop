.PHONY: install dev native-dev build check frontend lint clean help release desktop-entry

help:
	@echo "make install   - install npm dependencies"
	@echo "make dev       - run the desktop app in development mode"
	@echo "make native-dev - run the experimental native egui app"
	@echo "make frontend  - run only the Vite dev server (http://localhost:1420)"
	@echo "make build     - build and bundle the app"
	@echo "make check     - type-check the frontend and cargo check the backend"
	@echo "make lint      - cargo clippy"
	@echo "make release V=x.y.z - bump the version, tag and push (starts the release build)"
	@echo "make desktop-entry - register the app icon for the window and dock (dev runs)"
	@echo "make clean     - remove build output"

install:
	npm install

dev:
	npm run tauri dev

native-dev:
	cd src-tauri && cargo run --features native-ui --bin penguindb-desktop-native

frontend:
	npm run dev

build:
	npm run tauri build

check:
	npm run build
	cd src-tauri && cargo check
	cd src-tauri && cargo check --features native-ui --bin penguindb-desktop-native

lint:
	cd src-tauri && cargo clippy -- -D warnings

clean:
	rm -rf dist
	cd src-tauri && cargo clean

release:
	@test -n "$(V)" || { echo "Usage: make release V=x.y.z"; exit 1; }
	./scripts/release.sh $(V)

# Wayland takes the window icon from a .desktop file named after the app id.
desktop-entry:
	@mkdir -p $(HOME)/.local/share/applications $(HOME)/.local/share/icons/hicolor/256x256/apps
	cp src-tauri/icons/128x128@2x.png $(HOME)/.local/share/icons/hicolor/256x256/apps/penguindb.png
	@for id in dev.jangalek.penguindb penguindb-desktop; do \
		printf '[Desktop Entry]\nType=Application\nName=PenguinDB\nExec=%s/src-tauri/target/debug/penguindb-desktop\nIcon=penguindb\nStartupWMClass=%s\nCategories=Game;\n' "$(CURDIR)" "$$id" > $(HOME)/.local/share/applications/$$id.desktop; \
	done
	-update-desktop-database $(HOME)/.local/share/applications
	-gtk-update-icon-cache -f $(HOME)/.local/share/icons/hicolor
	@echo "Done - restart the app."
