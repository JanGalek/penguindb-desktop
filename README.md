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

The repository needs two secrets: `TAURI_SIGNING_PRIVATE_KEY` (content of the private key) and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` (the password of the key). Generate a new pair with `npx tauri signer generate -w ~/.tauri/penguindb.key` (GitHub does not accept an empty secret, so protect the key with a password) and put the public key into `plugins.updater.pubkey` in `tauri.conf.json`.
