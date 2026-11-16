# PenguinDB Desktop

Desktop companion for [PenguinDB](https://penguindb.jangalek.dev). Tauri 2 (Rust) + Vite/TypeScript + Tailwind 4, with the same design tokens as the website.

Planned: configure launchers (Steam, Lutris, Heroic, Bottles) from compatibility reports, manage runners, environment variable profiles and game optimisation toggles.

```bash
npm install
npm run tauri dev     # run the app
npm run tauri build   # bundle
```

Linux needs the webkit2gtk-4.1 development packages. The server address is set in Settings (default `https://penguindb.jangalek.dev`); API calls go through the Rust side (`src-tauri/src/api.rs`).

## Shared runners

On first launch, the app offers to enable shared runners and import existing copies; choosing later leaves sharing disabled and the wizard accessible from Runners. Enabling sharing again opens the wizard. When enabled, new installs use `$XDG_DATA_HOME/penguindb/runners` (normally `~/.local/share/penguindb/runners`) and link compatible detected launchers. In Flatpak, the host-visible default is `~/.local/share/penguindb/runners` so native Steam can use the same files. Disabling sharing offers to retain existing links or replace them with verified independent copies; the shared originals remain. New installs then go to one selected launcher.

Close games and launchers before migration. Choose the source when several copies have the same kind and name. An existing shared copy is never overwritten; other original copies are left untouched. After copying and verifying, the selected original is atomically replaced by a link, and its original directory remains as a hidden `.penguindb-backup-*` beside the link. Backups use disk space: remove them manually only after closing the launcher and checking the shared copy. Absolute links and links pointing outside a runner cannot be safely relocated and are rejected. Errors and backup paths are displayed; reopen the wizard to retry.

During migration, the wizard shows an activity indicator, an estimated progress bar and a live log of copying, verification and launcher linking. Progress counts completed file operations rather than bytes, so large files may take longer; the log remains visible with the results.

Flatpak launchers may need access to the shared folder. In a native app install, the optional Flatpak checkbox grants detected compatible apps persistent per-user read-only access via `flatpak override`. The Flatpak build cannot change another app's host permissions; configure those manually with Flatseal or `flatpak override`. Permission failures are shown as warnings. Remove a launcher link to disconnect only that launcher. Removing a runner from the shared store deletes its detected launcher links and the shared copy after confirmation.

Settings shows the shared runner folder and allows changing it by typing a path or using the app's folder browser to select or create an empty folder. Moving copies and verifies the contents, leaves a backup beside the old folder and replaces the old path with a link to keep existing launcher links working; retain this old-path link. A nonempty folder cannot be changed without moving its contents. The destination must be empty or a new path with an existing parent folder. Existing Flatpak launcher links require explicit permission for the new path.

The app's file and folder picker is also used for installers, game programs and custom launchers. Runner usage shows detected installed games and, separately, Bottles environments; shared links are aggregated by their actual target. Counts are a lower bound: not every launcher default or custom command can be resolved, and native Steam games are not assumed to use Proton. Inspect usage before uninstalling.

Steam compatibility tool identifiers come from their manifests. A `Latest` alias is associated with an installed Proton version only when their version metadata matches; detected usage includes games using matching separate alias copies, which are not removed when the version is uninstalled. Runner scans are cached in memory for five minutes and release lists use the API cache. Refresh clears the desktop caches and scans again; the server may still return its own cached release list. Runner changes made in the app also trigger a new scan. Release lists are paginated and can be filtered to versions installed in the selected folder. Changelog displays database-synced release notes with Markdown formatting when the API provides the rendered HTML.

For matched installed versions in the selected folder, Verify downloads the available release archive and compares its extracted contents and permissions to the installed files; it is not a signature check. Reinstall also downloads that archive and keeps the original as a hidden backup. Close games and launchers before reinstalling. Versions without a matching available release cannot be verified this way.

## Gaming tools

The Gaming tools wizard groups GameMode, MangoHud, Gamescope, Goverlay, vkBasalt, nvtop, CoreCtrl, LACT, Protontricks and OBS VkCapture by purpose under Gaming, Monitoring & GPU, and Other tabs. Selections persist across tabs and are shown together for review. It uses the Fedora, Debian/Ubuntu or Arch-family package manager (including CachyOS) after confirmation and polkit authentication (`pkexec`). Package availability depends on the distribution and enabled repositories. For example, Fedora's LACT package requires its COPR repository or a manually installed upstream RPM, while OBS VkCapture may require manual installation. The wizard does not add repositories. Immutable and unsupported systems require manual installation. This manages host packages only; Flatpak launchers, Flatpak OBS and 32-bit games may need additional setup. LACT needs its service configured separately; GPU tuning with LACT or CoreCtrl can cause instability. GameMode, MangoHud, Gamescope and OBS Game Capture can be enabled in an Environment profile; vkBasalt needs separate configuration.

The wizard can reinstall packages and check for updates. Fedora checks refresh repository metadata; Debian/Ubuntu and Arch-family (including CachyOS) checks use existing package metadata, which may be stale. On Debian/Ubuntu, refresh it with the system package manager. On Arch-family systems, refresh package databases only as part of a full system upgrade outside PenguinDB to avoid partial upgrades; reinstalling is blocked when the local databases show an update or the package is outside configured repositories. The wizard does not manage AUR packages or add repositories.

## Releases and updates

Run `make release V=0.2.0` (or `scripts/release.sh 0.2.0`): it bumps the version in `package.json`, `package-lock.json`, `src-tauri/Cargo.toml` and `src-tauri/tauri.conf.json`, commits, tags `v0.2.0` and pushes. Pushing a tag like that runs `.github/workflows/release.yml`, which builds the AppImage, deb, rpm, Arch package and Flatpak bundle, and publishes them together with the signed `latest.json` used by native-package installs to update themselves. The pacman package also supports CachyOS. On SteamOS, download the Flatpak bundle from the website and install it with `flatpak install --user ./PenguinDB_<version>_x86_64.flatpak`; install newer bundles manually from the same page. Its runner manager uses the host-visible `~/.local/share/penguindb/runners` folder and can see Steam libraries in the home directory and `/run/media` (including the Deck's SD card). The app needs home, `/run/media`, and supported launchers' Flatpak data directories to manage those files. When applying settings to Steam, close it manually first and restart it after; the sandbox cannot inspect or restart host Steam. Flatpak gaming-tool installation is disabled because it cannot safely manage host packages. The workflow fails when the tag does not match the version in `tauri.conf.json`.

The repository is private, so the app never talks to GitHub directly: its update endpoint is `https://penguindb.jangalek.dev/desktop/latest.json`. The website reads the releases with a GitHub token (a fine-grained token with read access to *Contents* of this repository, set on the website in Admin → Settings → Desktop app releases, or in the `DESKTOP_RELEASES_TOKEN` environment variable) and serves the packages from `/desktop/download/<file>` and `/download`.

The repository needs two secrets: `TAURI_SIGNING_PRIVATE_KEY` (content of the private key) and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` (the password of the key). Generate a new pair with `npx tauri signer generate -w ~/.tauri/penguindb.key` (GitHub does not accept an empty secret, so protect the key with a password) and put the public key into `plugins.updater.pubkey` in `tauri.conf.json`.

Fedora COPR packaging, optional GitHub Actions publishing, and the complete release procedure are documented in [packaging/COPR.md](packaging/COPR.md). Releases scan available Git history for potential secrets before publishing. COPR publishing is disabled until explicitly configured. COPR publishes the source RPM, including the desktop application's source, even if this repository is private. COPR builds use DNF for updates instead of the in-app updater.
