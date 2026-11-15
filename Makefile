.PHONY: install dev build check frontend lint clean help release

help:
	@echo "make install   - install npm dependencies"
	@echo "make dev       - run the desktop app in development mode"
	@echo "make frontend  - run only the Vite dev server (http://localhost:1420)"
	@echo "make build     - build and bundle the app"
	@echo "make check     - type-check the frontend and cargo check the backend"
	@echo "make lint      - cargo clippy"
	@echo "make release V=x.y.z - bump the version, tag and push (starts the release build)"
	@echo "make clean     - remove build output"

install:
	npm install

dev:
	npm run tauri dev

frontend:
	npm run dev

build:
	npm run tauri build

check:
	npm run build
	cd src-tauri && cargo check

lint:
	cd src-tauri && cargo clippy -- -D warnings

clean:
	rm -rf dist
	cd src-tauri && cargo clean

release:
	@test -n "$(V)" || { echo "Usage: make release V=x.y.z"; exit 1; }
	./scripts/release.sh $(V)
