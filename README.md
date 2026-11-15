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

Pushing a tag such as `v0.2.0` runs `.github/workflows/release.yml`, which builds the AppImage, deb and rpm packages and publishes them together with the signed `latest.json` the app uses to update itself. The tag must match `version` in `src-tauri/tauri.conf.json` (also bump `package.json` and `src-tauri/Cargo.toml`).

The repository is private, so the app never talks to GitHub directly: its update endpoint is `https://penguindb.jangalek.dev/desktop/latest.json`. The website reads the releases with a GitHub token (a fine-grained token with read access to *Contents* of this repository, stored in the admin settings as `desktop.token`, or in the `DESKTOP_RELEASES_TOKEN` environment variable) and serves the packages from `/desktop/download/<file>` and `/download`.

The repository needs two secrets: `TAURI_SIGNING_PRIVATE_KEY` (content of the private key) and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` (the password of the key). Generate a new pair with `npx tauri signer generate -w ~/.tauri/penguindb.key` (GitHub does not accept an empty secret, so protect the key with a password) and put the public key into `plugins.updater.pubkey` in `tauri.conf.json`.
