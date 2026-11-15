# PenguinDB Desktop

Desktop companion for [PenguinDB](https://penguindb.jangalek.dev). Tauri 2 (Rust) + Vite/TypeScript + Tailwind 4, with the same design tokens as the website.

Planned: configure launchers (Steam, Lutris, Heroic, Bottles) from compatibility reports, manage runners, environment variable profiles and game optimisation toggles.

```bash
npm install
npm run tauri dev     # run the app
npm run tauri build   # bundle
```

Linux needs the webkit2gtk-4.1 development packages. The server address is set in Settings (default `https://penguindb.jangalek.dev`); API calls go through the Rust side (`src-tauri/src/api.rs`).

## Releases and updates

Run `make release V=0.2.0` (or `scripts/release.sh 0.2.0`): it bumps the version in `package.json`, `package-lock.json`, `src-tauri/Cargo.toml` and `src-tauri/tauri.conf.json`, commits, tags `v0.2.0` and pushes. Pushing a tag like that runs `.github/workflows/release.yml`, which builds the AppImage, deb and rpm packages and publishes them together with the signed `latest.json` the app uses to update itself.  The workflow fails when the tag does not match the version in `tauri.conf.json`.

The repository is private, so the app never talks to GitHub directly: its update endpoint is `https://penguindb.jangalek.dev/desktop/latest.json`. The website reads the releases with a GitHub token (a fine-grained token with read access to *Contents* of this repository, set on the website in Admin → Settings → Desktop app releases, or in the `DESKTOP_RELEASES_TOKEN` environment variable) and serves the packages from `/desktop/download/<file>` and `/download`.

The repository needs two secrets: `TAURI_SIGNING_PRIVATE_KEY` (content of the private key) and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` (the password of the key). Generate a new pair with `npx tauri signer generate -w ~/.tauri/penguindb.key` (GitHub does not accept an empty secret, so protect the key with a password) and put the public key into `plugins.updater.pubkey` in `tauri.conf.json`.
