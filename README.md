# PenguinDB Desktop

Desktop companion for [PenguinDB](https://penguindb.jangalek.dev). Tauri 2 (Rust) + Vite/TypeScript + Tailwind 4, with the same design tokens as the website.

Planned: configure launchers (Steam, Lutris, Heroic, Bottles) from compatibility reports, manage runners, environment variable profiles and game optimisation toggles.

```bash
npm install
npm run tauri dev     # run the app
npm run tauri build   # bundle
```

Linux needs the webkit2gtk-4.1 development packages. The server address is set in Settings (default `https://penguindb.jangalek.dev`); API calls go through the Rust side (`src-tauri/src/api.rs`).
