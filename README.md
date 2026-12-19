# PenguinDB Desktop

**Your Linux game library, community compatibility reports and gaming tools in one native app.**

PenguinDB Desktop is the native Rust/egui companion for
[PenguinDB](https://penguindb.jangalek.dev). Find settings that worked for other
players, compare games with your hardware, and manage your local launchers,
game clients and Wine/Proton runners.

**Linux x86_64 · Rust + egui · [MIT licensed](LICENSE)**

[Download](https://penguindb.jangalek.dev/download) ·
[GitHub releases](https://github.com/JanGalek/penguindb-desktop/releases/latest) ·
[Nightly builds](https://github.com/JanGalek/penguindb-desktop/releases/tag/nightly) ·
[Contributing](#contributing)

> This README describes the current source branch. Published releases can lag
> behind; check their release notes for available features. Nightly builds are
> development snapshots and may be unstable.

## Features

- **Games and compatibility:** browse the catalogue, community reports, ProtonDB
  information, anti-cheat notes, system requirements, screenshots and videos.
- **Your library:** discover Steam, Lutris and Heroic libraries, match games to
  PenguinDB, and open supported installation flows in their launchers.
- **Game clients:** browse Steam, Battle.net, EA app, Ubisoft Connect, Epic Games,
  GOG Galaxy and more; register local installations and review verified per-game
  launch recipes.
- **Runners:** install and manage compatible builds, inspect detected usage,
  maintain GE-Proton Latest aliases, and optionally share runners across launchers.
- **PrefixNest:** install and update a desktop-managed copy, then manage local
  runner sources, reusable bases, isolated prefixes and registered applications.
  Existing system or package-manager installations are never replaced.
- **Profiles and installers:** manage environment variables, launch arguments and
  wrappers, apply report settings, run trusted Windows installers, and create
  custom launchers.
- **Your hardware:** detect the current system, compare it with game requirements,
  and manage saved system profiles.
- **Community and account:** submit compatibility reports, suggest missing games,
  sync supported account data, and back up native settings.
- **Gaming tools:** review installation and update actions for GameMode, MangoHud,
  Gamescope and other tools on supported distributions. Host package installation
  is disabled in the Flatpak build.

Browsing public information does not require an account. Submitting reports,
syncing account data and managing saved account systems require a PenguinDB login.
Some moderation, account-management and community actions open the website.
Windows and macOS platform filters describe catalogue metadata; this application
runs on Linux, not Windows or macOS.

## Screenshots

![PenguinDB game catalogue with community compatibility ratings](https://penguindb.jangalek.dev/desktop/native-games.webp)

![Game client catalogue and local installation management](https://penguindb.jangalek.dev/desktop/native-game-clients.webp)

More screenshots are available on the [download page](https://penguindb.jangalek.dev/download).
The interface can differ between releases.

## Install

Download a package from [GitHub Releases](https://github.com/JanGalek/penguindb-desktop/releases/latest)
or the [PenguinDB download page](https://penguindb.jangalek.dev/download).
Official packages target Linux x86_64.

| System | Package |
| --- | --- |
| Debian, Ubuntu and derivatives | `.deb` |
| Fedora | `.rpm` built for your Fedora release |
| openSUSE Tumbleweed | Tumbleweed `.rpm` |
| Arch Linux, CachyOS and compatible systems | `.pkg.tar.zst` |
| SteamOS / Steam Deck | `.flatpak` bundle |
| Other Linux distributions | `.AppImage`, subject to host runtime requirements |

Use the package manager or graphical installer for your distribution. Do not mix
RPMs built for different distributions. Not every format is available in every
release or nightly build.

In a directory containing just the AppImage you downloaded, make it executable
and run it:

```bash
chmod +x PenguinDB_*.AppImage
./PenguinDB_*.AppImage
```

If the directory contains multiple AppImages, use the exact filename instead of
the wildcard.

For the SteamOS Flatpak bundle, select the downloaded file in your file manager
or, in a directory with just that bundle, run
`flatpak install --user ./PenguinDB_*.flatpak`.
This is a downloadable bundle, not a claim that PenguinDB is published on Flathub.
AppImages and Flatpak bundles need a newer package installed manually for updates;
the native app has no in-app self-updater.

Embedded video playback additionally needs libmpv and yt-dlp. Typical runtime
packages are `mpv-libs` and `yt-dlp` on Fedora, `libmpv2` and `yt-dlp` on recent
Debian/Ubuntu (`libmpv1` on older Ubuntu), or `mpv` and `yt-dlp` on Arch.
The Flatpak bundles its video dependencies. Account sign-in uses a Linux Secret
Service keyring, such as GNOME Keyring or a compatible desktop service.

### First steps

1. Open **Launchers** and scan your existing libraries.
2. Match a game to PenguinDB or browse the **Games** catalogue.
3. Read compatibility reports and compare requirements with your system.
4. Review a report's **Try this** settings in **Environment** before applying them.
5. Optionally sign in to submit your own reports and sync supported account data.

Close games and affected launchers before changing runners, migrating shared
installations or applying Steam configuration. Runner migrations retain backups;
keep them until you have checked that the new setup works.

## API and connection

The app uses the [PenguinDB API](https://github.com/JanGalek/penguindb.jangalek.dev/blob/master/docs/api.md).
When the server's rate limit is enabled, it allows an average of 120 requests per
minute per public IP, with a burst of 30 extra requests. People sharing an IP
also share this limit, including signed-in users.

If a request reports HTTP 429, wait briefly and retry; the shared API client
does not automatically retry rate-limited requests. Some public GET requests
can instead use cached data when the API fails, including older cached results.
Account requests are not served from this public cache.

## Build from source

Install a current stable [Rust toolchain](https://rustup.rs/), Git, Make, and the
development packages for DBus, OpenGL, Wayland and X11.
For Debian/Ubuntu, the native build dependencies used by CI are:

```bash
sudo apt-get install build-essential pkg-config libdbus-1-dev libgl1-mesa-dev \
  libwayland-dev libx11-dev libxcursor-dev libxi-dev libxkbcommon-dev libxrandr-dev
```

Clone the public repository and run against the production API:

```bash
git clone https://github.com/JanGalek/penguindb-desktop.git
cd penguindb-desktop
cargo run --locked
```

`cargo run` defaults to `https://penguindb.jangalek.dev` when
`PENGUINDB_API_BASE` is unset. You do not need to run the website locally to use or
work on the desktop application. The embedded-video runtime requirements above
also apply to source builds.

```bash
make build     # production release binary: target/release/penguindb-desktop
make check     # format-check, test and check the native app
make lint      # Clippy with warnings treated as errors
```

### Local backend development

Use `make dev` only when you want the local PenguinDB backend:

```bash
make dev
make dev DEV_API_BASE=http://127.0.0.1:8081
```

The default development address is `http://127.0.0.1:8080`, including matching,
authentication and submissions. The address is selected at compile time through
`PENGUINDB_API_BASE`; `make build` explicitly clears that override and builds for
production. API calls go through the shared Rust client in [src/api.rs](src/api.rs).

Development servers have separate system-keyring token accounts, so local sign-in/sign-out cannot read, replace or delete the existing production token. Public API cache entries are also keyed by server address. Native profiles, launcher configuration and other local preferences remain shared; development mode is not a sandbox for launcher actions.

## Tests

Unit tests live in `tests/unit/`, mirroring the production modules in `src/`. Each production module loads its test file using `#[cfg(test)]` and `#[path = "..."]`, so tests retain access to private helpers without exposing them in the public API. Test module names and filters remain unchanged; the files are not separate Cargo integration-test targets.

```bash
cargo test --locked                    # all regular tests
cargo test --locked runner_usage       # runner-usage tests
cargo test --locked -- --ignored       # explicit checks against this machine
```

The ignored checks read local launcher libraries, hardware and Steam configuration; they do not modify Steam configuration. Keep new unit tests in the corresponding external test module rather than adding inline test bodies to production files.

## Contributing

Bug reports, focused pull requests and documentation improvements are welcome.
Use [GitHub Issues](https://github.com/JanGalek/penguindb-desktop/issues) for
reproducible bugs and feature proposals. Include the app version, distribution,
package format, affected launcher/client and steps to reproduce. Redact tokens,
account information and private paths from logs or screenshots.

Before submitting a pull request, run `make check` and `make lint`. Keep changes
focused, add regression tests for changed behavior, and document user-visible
changes. New native UI should reuse [src/native_ui/components](src/native_ui/components)
and keep background work off the UI thread. Do not add credentials or private
configuration to the repository.

For project-specific behavior and troubleshooting, expand the notes below.

## Feature details

<details>
<summary>Detailed feature behavior and troubleshooting</summary>

### Gaming clients

**Game clients** in the sidebar (application-window icon with Play) reads the database-backed, administrator-maintained
client catalogue. Battle.net, EA App, Ubisoft Connect, Epic Games, GOG Galaxy,
itch, legacy Origin and Steam are initial entries, not a closed list. New catalogue codes
can be registered locally through the generic client adapter; adding metadata never
introduces remotely supplied commands or executable paths.
The searchable catalogue includes cached covers, descriptions and Windows/Linux/macOS
filters in a responsive game-card-style grid, with landscape covers above names and
platforms. The cover and metadata open client detail; descriptions are also available on hover.
Registered installations and their open/edit/link/scan/remove actions appear inside
their matching client card, including multiple installations of the same client.
Local-only clients remain accessible as cards when catalogue metadata is unavailable.
Steam's card and detail reuse the existing native/Flatpak launcher scan and library,
with **Open Steam**, an installed Steam-game count, **View installed games** and
**Rescan Steam**. Steam is not duplicated in the Wine-client registry and has no
generic registration or Windows-installer wizard. The library shortcut selects
installed Steam games, excluding Non-Steam entries; those remain accessible through
the existing launcher filters. A detected Steam installation also gets an offline
fallback card if its catalogue metadata is unavailable. Proton remains a runtime.
Shared import, registration and installation controls stay above the catalogue and its filters.
Client detail lists unique connected games with pagination
and the client's local installations. **View game** opens the native game detail;
**Link with…** prepares the existing binding editor scoped to that client.
Client detail uses a responsive cover-and-information header and a grid of game cards.
The linked-games section is spaced separately below local installations.
**View game**, game titles and covers open the native detail and return to Game clients
with its Back action. Links started from a known game keep its identity read-only;
only optional verified launch metadata is editable under **Advanced launch settings**.
**Register existing client** and **Install Windows client** reuse the existing
registration and trusted-installer workflows. The management panel also remains
available under **Launchers → Gaming clients**.
macOS is catalogue metadata only: this Linux app cannot execute Mac binaries,
and Mac-only/Linux-only clients cannot use the Windows installer wizard.
Client metadata and linked-game pages load network-first with persistent offline
fallback; root-relative client cover URLs resolve against the website origin and
use the shared disk/texture cache with visible-image scheduling.
The image loader accepts `/game-client-covers/<id>` only from the configured
website origin or the HTTPS production website, just like article/guide covers.
Import detected installations or register
an existing absolute prefix and client executable. Multiple instances of the same
client are supported; each keeps its own Wine/Proton runner and environment profile.
Client import also reads Steam Non-Steam shortcuts and their existing compatibility
prefixes. A Steam-managed client opens through its original shortcut, retaining
Steam's selected Proton build, launch options and environment even when its EXE is
outside the Steam prefix. Its runtime fields are read-only in the registration
editor; change them in Steam. Removed or changed shortcuts are revalidated before
opening, and ambiguous prefixes require manual review. Such registrations offer
**Open client**, not a guessed direct game launch or a system-Wine fallback.
**Refresh client catalogue** loads added entries. Custom catalogue codes can also
be entered explicitly when offline. Native Linux apps, including itch, are registered
with their executable and profile without a Wine prefix; Windows clients use Wine/Proton.
GOG is the storefront, while GOG Galaxy is its optional client: DRM-free GOG games
do not automatically require Galaxy. Likewise, itch is both a storefront and an
optional app, recorded as separate metadata.
Removing a registration removes only its local game links, never its prefix or files.
Changing a shared runtime requires acknowledging its impact on linked games.
Epic installations also offer **Scan installed games** for manifest-backed entries.
Detected titles and catalogue IDs require an explicit manual PenguinDB link; they
are not treated as verified product-launch targets.

**Install a client** opens the official download site and runs a user-selected,
explicitly trusted local `.exe`/`.msi` installer in a new Wine/Proton environment.
After the installer exits successfully, select the actual installed client executable
and save its registration. The selected folder must not contain an existing prefix.
Installer profiles currently support environment variables only; profiles containing
wrappers or arguments are rejected explicitly instead of silently ignoring them.
Full profiles can be assigned to the registered client afterward.
Origin is legacy: existing registrations are supported,
but new Origin installations are not offered.

Game details show directly connected clients, without distribution or requirement status.
The API's top-level client list is authoritative, including an empty list; old offline
responses fall back to deduplicated legacy clients without guessing conflicting product IDs.
**Link this game** selects a particular installed client and records its local scope,
optional verified product ID and in-prefix game executable. **Play** is enabled only
for a supported, validated target; otherwise use **Open client** and install or start
the game inside that client. No client ownership, product IDs or unsupported
per-game installation links are guessed. Steam, Lutris and Heroic installation
actions continue to use their existing supported workflows.

Client definitions can supply a sourced `launch` recipe: an executable **basename**,
an array of separate arguments with `{productId}`, and an HTTPS verification source.
The link dialog previews the resolved arguments and requires **I reviewed these
arguments and want to enable Play** before saving them into the local binding.
Unreviewed links remain **Open client** only. The registered executable, prefix,
runner and environment profile are reused; the recipe cannot supply a path, runner,
environment or shell command. The executable basename must match, product IDs use
safe ASCII identifier characters, and Steam-managed shortcuts remain Steam-managed.
Saved recipes work offline and are never replaced automatically by catalogue changes;
**Load current catalogue launch recipe** prepares an update for review. Old bindings
without a recipe must be reviewed through **Edit link** before Play becomes available.
There is no game-slug-specific launch adapter.

Initial recipes cover Battle.net (`--exec=launch {productId}`), EA app
(`origin2://game/launch?offerIds={productId}&autoDownload=1`) and Ubisoft Connect
(`uplay://launch/{productId}`). The website migration fills missing product IDs on
existing Battle.net connections for WoW, Diablo III, Diablo IV and Diablo II:
Resurrected. Other clients/unknown IDs remain **Open client** only, while Steam
continues to use its existing library integration.

Compatibility reports can additionally record the storefront and clients used,
independently of the installation manager and runner. These optional fields remain
compatible with older API responses and reports.

### PrefixNest

The **PrefixNest** page can install the latest stable x86_64 or ARM64 release in
the desktop app's user data directory, or update that managed copy after checking
GitHub Releases. It verifies the asset URL, size and SHA-256 digest from GitHub
metadata, checks the executable's reported version, then replaces the managed
binary atomically. This checksum detects corruption but is not a publisher
signature. Existing system, Cargo and package-manager installations are never
replaced; if one is detected, installing from the page creates a separate
desktop-managed copy, which this app then prefers. Network checks and updates are
explicit user actions.

The page also registers local Wine/Proton sources, creates reusable bases and
isolated prefixes, runs Windows installers, registers discovered or existing
executables, configures environments and launches registered applications.
It detects Steam and installed Wine/Proton runners on entry, pre-fills the Steam
path and selected runner, and lets you rescan or choose another detected runner
before explicitly adding it as a source. Prefix removal requires explicit
confirmation because it deletes the prefix data.

On **Install**, select **PrefixNest** to install an `.exe` using a configured
PrefixNest source. The app creates a base and prefix in PrefixNest's data
directory, runs the installer, and offers discovered executables for registration
and addition to the desktop's custom launcher. The existing direct Wine/Proton
method remains available and supports its own games folder. The selected
environment profile applies to the installer and game; profiles that override
`HOME`, `XDG_DATA_HOME` or `XDG_CONFIG_HOME` cannot be used with PrefixNest
because they would change its storage. Failed installations may leave a base or
prefix, which can be reviewed on the PrefixNest page. PrefixNest requires its
data directory to be on a filesystem that supports reflinks.

The website's **Open in PenguinDB Desktop** link uses `penguindb://game/<slug>`.
It opens the native game detail only: it cannot install, launch or supply local paths
or commands. Linux packages register this protocol, and links are forwarded to the
running app through a private per-user Unix socket.

The clean-gaming design uses charcoal surfaces, violet accents, consistent typography and shared controls throughout the app. Navigation is grouped into Library, Play & Tools and Workspace; below 1100 points it becomes an icon rail with tooltips, leaving more room for the content. The contextual toolbar's **Find a game** opens the catalogue and shows a pointing-hand cursor on hover. Each page has its own scroll position. Content is centered up to 1600 points, with Install and Settings forms limited to 1040. Home uses responsive metrics, a library/catalogue hero and fully clickable shortcut cards. Game details have a larger artwork header, and runner releases use separated cards with the newest release highlighted.

Enabled buttons and click-only controls share a pointing-hand hover cursor, including back buttons, selectors, dialog close icons and custom titlebar controls. Button styling supplies the normal cursor; a shared egui plugin covers custom controls that bypass it. Disabled controls do not show a hand, and text editing, dragging, resizing and explicitly chosen cursors keep their own behavior.

Text retains egui's original font families and sizes. Readability comes from brighter muted labels, panel separation and explicit line spacing in the Auto-match dialog rather than replacing the text font. Platform and hardware icons use the same Font Awesome Free 6.4 fonts as the website, registered as separate icon-only families. Their SIL OFL 1.1 copyright/license is included in `assets/fonts/fontawesome-OFL.txt` and available in Settings. Mouse-wheel line input moves 80 logical points per line (twice egui's native default); pixel-based trackpad movement remains unchanged, and nested scroll areas retain their normal input handling.

Ctrl/Cmd-wheel zoom retains egui's default sensitivity for both line-based wheels and pixel-based trackpads; only navigation scrolling is accelerated.

Environment profiles stack the selector above the editor below 960 available points, and editor fields switch to one column below 620 points. Values, assignments, persistence and action permissions remain page-owned. Column panels explicitly stack controls even inside horizontal layouts. Dialogs retain their centered, draggable behavior and show a pointing-hand cursor over the close icon; the initial runner offer is compact, while the migration wizard keeps its larger scrollable workspace. Shared panels, buttons, inputs, tabs and cards use the same design system, including the hardware and account sections.

The custom titlebar uses the app's theme and shows the current page or loaded game title, including in the OS taskbar. The website's mascot appears in the titlebar and application icons, not again in the sidebar. Drag its heading to move the window; double-click to maximize or restore. Minimize, maximize/restore and close controls use native viewport commands, and edge/corner resizing remains available when not maximized or fullscreen.

Game details separate **Overview**, **Requirements**, **Reports** and **Related & media** into responsive tabs. Launcher-card artwork and titles open the overview when a manual link, explicit match or cover-only API lookup provides a PenguinDB game; otherwise use **Match** or **Link manually** first. Footer actions remain independent, and **Reports** opens the reports tab directly. Runner recommendations, report submission and **Try this** profile import retain the originating launcher/game.

The compatibility-report dialog follows the website's six-step wizard: **Setup**, **Does it start?**, **Tweaks and problems**, **Performance**, **Your system**, and **Result**. Large selectable cards, a step counter and progress bar guide the questionnaire. Answers are explicit and validated before advancing; games that do not start skip tweaks/problems and performance. Back navigation preserves answers, notes, launch options and edited system details. System fields use a responsive grid. The result shows the suggested rating (adjustable by one tier), a report summary and notes; submitting is available only on this final step. Navigation stays outside the scrolling content, and Cancel closes without submitting. Installed runners retain their own scrollable list and recommended runners use a Font Awesome star; submitted runner names, versions and API payloads are unchanged.

Report options bypass the hourly API cache and reload whenever the dialog opens. Version choices merge the current API releases with deduplicated installed versions, marked **Installed**. Opening a report from a launcher game prefills its configured launcher and runner; catalogue details do so only when exactly one installed launcher/game matches. Steam tool identifiers and inherited compatibility defaults use the existing usage scanner, and Latest aliases resolve their real version from metadata instead of reporting “Latest”. Stock Steam Proton tools are included. Detection errors remain visible and ambiguous or unknown configurations require manual selection; no newest-release guess replaces a game's actual runner.

The detail header follows the website's rounded dark/violet hero: up to 208-point portrait artwork and a 48-point title, icon-labelled developer/publisher/engine metadata, genre/platform chips, launcher IDs and a separate glass-style compatibility card with the overall-score ring, report count, anti-cheat status and ProtonDB data. A small blurred backdrop is decoded from the same cover in the background worker, without another image request; missing artwork retains the gradient fallback. On wide screens the compatibility card sits beside the title; narrower layouts place it below the artwork and metadata. Missing scores remain explicitly unrated. Description and game facts form two columns when there is room and stack on compact windows. Reports follow the website with responsive cards, rating-colored author and status headers, setup chips, highlighted notes, system tiles and a separate launch-options block. Native tabs and report/runner actions remain unchanged.

**Auto-match games** opens a scope chooser for the entire selected launcher library, its current filters, or all detected game libraries. The intro, scope/count panel and footer note are visually separated, with explicit paragraph line heights; compact windows can scroll the dialog. Whole-library scopes include uninstalled games and ignore filters; Bottles environments are excluded. Duplicate launcher/game keys, manual links, successful matches and already-running matches are skipped. Up to four explicit matching requests run concurrently; progress, missing exact matches and individual API failures remain visible. Closing the dialog or changing pages does not stop the batch. **Stop after current requests** cancels queued work and retains results from requests already running. Another run can retry misses and errors. Successful **Match** and **Auto-match games** results now persist alongside manual links in `$XDG_CONFIG_HOME/penguindb-desktop/native-matches.json` (normally `~/.config/penguindb-desktop/native-matches.json`). Saved card metadata (cover URL, reports and rating) restores immediately on startup and after account-backup restoration, avoiding another cover-discovery API request. Use **Match** to refresh that metadata; **Unlink** removes the saved association. Older manual-link files remain readable, and existing multiple manual links retain precedence. Misses, errors and cover-only discovery do not create saved links. Results from obsolete requests cannot overwrite changed links or restored account backups. Results produced by older session-only versions need to be matched once again to save them.

When Steam-ID lookup misses, matching checks the title using the website's suggestion rules, including alternative names and release tags. Only a single exact candidate is linked automatically; similar or ambiguous games require manual selection. **Link manually** checks the prefilled title immediately, and a single unsuccessful **Match** opens this dialog. Bulk misses never open dialogs or submit suggestions automatically.

After checking the title, **Suggest game** opens a native form with an optional game link and note. Link a candidate instead, or explicitly confirm that similar results describe a different game. Sending requires sign-in; the server rechecks duplicates and applies the web form's moderation queue and pending limits. This workflow requires the server's new `GET /api/v1/game-requests` and `POST /api/v1/game-requests` endpoints to be deployed.

The shell has no continuous idle repaint or decorative animation; background work and pending spinners still request updates. A deterministic UI test verifies idle repaint scheduling, and a network-free 90-card library fixture reports warmed-up CPU layout plus tessellation timings (not GPU or API latency):

```bash
cargo test --locked --release native_ui::shell::tests::representative_library_frame_timing -- --exact --nocapture
```

The native egui app is the desktop application and the target of official Linux packages. Run `make dev` to start it. Home loads local launcher stats and the popular-games catalogue with cover art; the Games catalogue and game detail also show available covers. Images load asynchronously from the supported IGDB and Steam CDNs. Games supports catalogue search, sorting and pagination; its native detail screen shows game metadata, requirements, compatibility reports, variants, mods, guides, articles, videos and screenshots. Signed-in users can submit compatibility reports from the game detail screen, with a questionnaire and editable system details. Related games open in the native detail screen; screenshots and videos open in the native gallery, while article links open in the external browser. My System shows detected hardware and lets signed-in users create, edit, refresh, set default and delete saved systems. One selected system can be kept in sync automatically at startup; only its ID is stored locally, and detected equipment fills empty fields without overwriting user-entered values. Launchers lists detected libraries and games, supports installed-state filters, search and rescan, and can launch installed games. Match resolves Steam IDs first and otherwise requires an exact normalized title; manual links are also available, with no fuzzy guesses. Open Reports from a matched launcher game to apply an installed runner recommendation; Steam prompts before closing and restarting or requires manual closure for Flatpak. Custom launchers has native create, edit and delete screens for launchers and their games, including commands, working directories, environment variables, wrappers and arguments, plus winecfg, prefix restart and winetricks tools for configured Wine prefixes. Install runs a Windows installer in a selected Wine or Proton prefix and can add the installed program to a custom launcher. Native Environment profiles support custom variables, wrapper commands and arguments; assign them per game and apply them to Steam, Lutris, Heroic or custom launchers. Steam must be closed before applying profiles. Runners lists installed builds, downloads selected releases, shows detected usage and warnings, verifies versions matched to an available release, reinstalls with a backup, removes runners or links, and provides a shared-runner migration wizard. Settings can change the shared runner folder, sign in with optional two-factor authentication, store credentials in the Linux Secret Service keyring, sync installed runner presets and game libraries on demand, automatically sync installed runner presets at startup and after runner changes when enabled, back up and restore native profiles, assignments, manual matches and custom launchers, and submit problem reports. Gaming tools provides category-based install, reinstall and update actions with package status checks and a reviewed command on supported distributions. Native profiles and manual links are stored separately from the legacy Tauri webview data. To migrate existing webview profiles, assignments and manual matches, use the webview app's Settings → Back up now, then restore that account backup in native Settings; web toggle profiles are converted to their effective variables and wrappers, and multiple manual links per launcher entry are retained. Backups from either app preserve the other app's snapshot fields, and compatible custom launchers can be restored. Account profile/security management and other sections remain web-only or placeholders.

On a matched launcher's game detail, **Try this** imports a report's launch options as a native environment profile and assigns it to that game. Review the new profile in Environment before applying it.

Every report also offers **Install with PrefixNest**. The Install page shows
the reported runner, launch options and Winetricks, and requires a local `.exe`
installer and a manually selected configured source. Report settings are
untrusted and disabled by default: users may review and edit the converted
launch environment, wrappers and arguments and separately opt in to Winetricks.
Only simple Winetricks verbs are accepted; selected components are installed
before the game installer. Proton components additionally require an installed
Steam app ID and the exact Proton tool name; PrefixNest verifies the runner and
prefix selected by Protontricks. Failures stop installation and can leave
partial PrefixNest data for inspection. After installation, choose an executable
to add the game to the custom launcher and link it to the originating catalogue
game. Reviewed report launch settings are stored with that launcher entry.

Reports can record Winetricks and Protontricks verbs, manual installations and
Linux packages with optional notes. The report form enables these fields only
when the server advertises support; older reports still show their legacy
Winetricks list. In the PrefixNest installer only explicitly selected, validated
verbs are run. Manual and Linux package entries are informational only.

**Explain these options** expands the launch options into individual tokens and descriptions from the website's approved dictionary. Explanations are included in the report response and remain available offline when cached. Older servers or cached responses without them show an unavailable message; the report can still be opened on the website. This feature requires the updated reports API to be deployed.

Public game, report and runner API responses are cached on disk for one hour, with expired data available when the API is offline. Title checks for suggestions are always live and are never served from this cache. Clear the cache in Settings; authenticated account requests are never cached.

Runners shows releases for the selected source and installation folder, including available changelogs and actions for matched installed versions. The installed-only filter applies to that folder; expand “Manage all installed runners and folders” to manage other or unmatched installations. More releases can be loaded in batches.

Releases used through an installed `Latest` alias also show the alias name and detected usage, even without a standalone versioned folder. These releases remain visible with the installed-only filter. “Install separate copy” adds a versioned copy; GE-Proton installation also updates `Proton-GE Latest` as described below. Standalone verification and uninstall actions are not offered for an alias-only release.

Reusable native UI lives in `src/native_ui/components`: Home and Games share `GameCard`, while page headings, button styles, panels, rating badges and runner tabs use common helpers. Headings preserve the title and description styling; each page retains its own spacing, action buttons and responsive layout. Runners, Launchers, Custom launchers, My system and Gaming tools share an action-bearing header: actions sit on the right on wide layouts and stack below the description when less than 600 points are available. Descriptions wrap within the remaining width, and pages still control action handlers and enabled states. Components render UI and return egui responses; pages retain navigation, data loading and operation state. Game cards use caller-supplied stable IDs, not titles, so same-title games remain independently clickable. Cover loading stays in `CoverArt`. Catalogue and launcher cards share a padded, width-bounded body; launcher matching controls stay inside that padding. Cover placeholders include their border in the requested size, and loaded cover images have rounded corners. Gaming tools uses a reusable selection card with wrapped descriptions and warnings and a highlighted selected border; its page width never exceeds the available viewport.

Games, Runners and compatibility reports also share status messages and loading rows. Runner usage labels are a shared component, including a compact Steam-default marker and full details on hover. All native dialogs use a common viewport-constrained window builder: they initially open in the center and remain draggable, preserving any position chosen during the session. The shared-runner wizard adds inner scrolling. Shared confirmation actions render caller-styled confirm buttons and Cancel; pages retain ownership of actions and busy-state guards. A reusable result dialog displays manual Latest update results, backup paths and warnings (or failure details) with scrolling and dismissal rather than above the runner list. Each page still controls dialog size and closing permissions, including preventing closure during migration.

The installer and custom-game editor share a form-field component for labels and text editors. Callers retain the values, editor widths, hints, multiline settings and validation; installer actions and result messages use the common button and status helpers. The custom-game editor's eight fields are grouped in a dedicated stateless component, while parsing, validation and saving remain on the page. Custom-launcher editors and deletion, saved-system confirmations, account-backup confirmations and Steam runner application now use the same confirmation-action component as Runners, preserving their button styles and enabled states.

Catalogue and launcher covers use a shared inset cover component with 11 points of top and side padding. Card footers also have bottom padding; catalogue rating/report metadata wraps on narrow cards instead of widening them. Portrait and landscape covers keep their aspect ratio without cropping, and missing-cover placeholders use the same inset layout.

Catalogue and launcher grids have 18-point row and column gaps and adapt their column count to the window. Catalogue cards are normally 200–280 points wide and launcher cards 240–300, shrinking on narrower viewports rather than overflowing; sparse lists do not stretch cards across the window. Gaming tools uses a centered column up to 1440 points wide, with two tool cards per row from 900 available points and one on smaller windows.

Each grid card has an identity scope based on its game key and duplicate occurrence, so repeated library entries do not share popup IDs and resizing or reordering unique games preserves their widget state. Launchers and Install share a full-width environment-profile picker: long names truncate with the complete name available on hover, and users can select or clear a profile. Launcher cards label the profile field and separate it from the play/status row; pages still own assignments and persistence.

Steam libraries have an **All / Steam / Non-Steam** source filter, combined with installed/not-installed state and title or game-ID search. All is the default; the source choice is retained during the session but ignored for other launchers. Installation-tab counts reflect the selected source, independently of search. Filtering precedes the visible-card limit, and changing any filter resets the 90-card batch. The library-filter component groups the controls in a bordered panel, placing search beside the installation tabs on wide layouts and below them on smaller windows; launcher selection uses the same shared tab styling.

Uninstalled Steam games read their names from the local `appcache/appinfo.vdf` (formats 27–29); installed manifest names remain unchanged. Cards without local names fall back to manual links, saved matches or bounded PenguinDB metadata lookups, even when a Steam cover is available. Missing names in both sources retain the app ID, and metadata errors remain visible. **Install** on an uninstalled Steam game opens the detected native or Flatpak Steam installation dialog (through the host URL handler in the sandbox). It does not download games itself or close running clients. Use **Rescan** after Steam finishes installing; installed games retain **Play**, and Non-Steam entries do not offer Steam installation.

Steam's library metadata cache also contains Non-Steam shortcut IDs, including deleted shortcuts. IDs with the shortcut high bit set are excluded from Steam-game discovery and installation; current Non-Steam entries come only from `shortcuts.vdf`. Their cached metadata therefore cannot create duplicate uninstalled Steam entries or phantom entries for removed shortcuts.

Game-detail headers and uninstalled library cards offer installation through **Steam**, **Lutris**, and **Heroic (Epic Games / GOG / Amazon Games)** where supported. Details use valid catalogue launcher IDs or the originating uninstalled library entry; Heroic additionally requires the exact game and store in its detected library, while Lutris requires a detected launcher and an installer slug. Already-installed entries, unsupported sources, and Non-Steam shortcut IDs do not offer installation. Buttons open the launcher's own installation UI, with visible success/error messages; rescan the library afterwards.

Lutris uses `lutris:install/<slug>`. Heroic's supported `heroic://launch/<runner>/<app-id>` protocol prompts to install uninstalled games; there is no invented `heroic://install` link. Heroic store identity is retained from its library cache, including Amazon's `nile_config/nile/installed.json` state, and is rechecked immediately before opening the link. Installed games, unknown ownership/store, or metadata errors are refused instead of risking a launch or the wrong store. Native/Flatpak routing and sandbox host handlers match Steam's existing behavior. Bottles environments and custom launchers have no supported per-game install deep link and do not receive a misleading button; the separate Windows-installer workflow remains available.

Launcher artwork accepts both local image paths and supported CDN URLs; Steam uses its local cache when available and otherwise its CDN, including older `/steam/apps/` URLs. Missing or failed launcher images automatically fall back to PenguinDB API covers, using Steam app IDs or exact normalized titles (and existing manual links), without fuzzy guesses. Lookups run in bounded background batches for visible cards and do not repeat completed or failed lookups every frame. Automatic cover lookup is separate from report matching and does not create or change game links. Manual matches take precedence, and outdated lookup results are ignored after a link changes. The shared `LibraryCard` keeps covers and left-aligned titles inset, shows loading while queued or awaiting the API, and preserves lookup errors with full details on hover; pages retain all game actions.

When no cover is available, native cards and details use the website's purple/slate/fuchsia gradient and gamepad motif instead of an empty text panel. The portrait fallback is rendered locally and cached separately from real artwork, so it works offline without preventing API fallback. Loading still shows a spinner until requests finish, and image errors remain available on hover.

Remote covers, article/guide images, video previews and gallery screenshots also use a persistent SQLite cache of the original compressed image bytes. It survives restarts and RAM-texture eviction, with no time expiration. Keys include the complete URL (including version/query parameters) and the card/gallery decoding profile. Images with unchanged URLs remain cached until least-recently-used eviction or an explicit clear. Downloads still use the existing source validation, disabled redirects and byte/decode limits; URLs containing credentials are rejected before caching. Local launcher files are read directly rather than duplicated on disk.

The loading indicator covers disk reads, image decoding and GPU-texture preparation as well as network downloads. A disk-cache hit still loads asynchronously but does not send an image HTTP request. Cards whose cover URL is not yet known may additionally wait for the separate API cover lookup; saved explicit matches restore that URL without this lookup.

Cache I/O and image processing run in blocking workers rather than blocking the asynchronous request queue. Remote card and local-launcher artwork batches allow up to six requests; full-resolution gallery batches use one to bound decoded-image memory. Dev builds retain debug information while optimizing the native crate and image-processing dependencies, including generic pixel-processing loops. The actual-cache performance test reads a local sample without changing the live cache, measures the complete worker pipeline on an isolated database copy with outbound HTTP disabled, and checks a batch of up to 24 images against a one-second local budget:
`PENGUINDB_API_BASE=http://127.0.0.1:8080 cargo test --locked --lib cached_image_decode_timing -- --ignored --nocapture`.

**Settings → Image cache** shows disk usage and image count, refreshes usage, saves the maximum size and clears the image cache independently of API data. The slider starts at **256 MiB**, defaults to **512 MiB**, offers 1–64 GiB presets and ends at **Unlimited**. Changes apply through **Save size**. Unlimited disables size-based eviction, so the cache can grow until disk space is exhausted; per-image download/decode limits remain unchanged. The preference stores unlimited as `limitMib: null`. Existing limits below 256 MiB are upgraded to 256 MiB; other existing finite values remain unchanged until the slider is moved. Reducing a finite limit immediately prunes old images; the limit includes SQLite metadata. An individual image that cannot fit is displayed without being retained. Clearing also resets the shared RAM cover cache and prevents earlier in-flight downloads from writing back. Cache operations run off the UI thread and report errors explicitly. Data lives in `$XDG_CACHE_HOME/penguindb-desktop/images.sqlite3` (normally `~/.cache/penguindb-desktop/images.sqlite3`); the size preference is kept separately in `$XDG_CONFIG_HOME/penguindb-desktop/image-cache.json` (normally `~/.config/penguindb-desktop/image-cache.json`).

API requests, cover loading, library scans and other pending operations show animated loading indicators with explanatory text. Existing results remain visible during refresh where supported. Missing or failed covers stay static, and request errors remain visible instead of leaving a perpetual spinner.

Card artwork and media previews are requested only when their image area enters the viewport, then loaded in a shared bounded batch. **Show more** can expand beyond the 96-texture RAM cache without repeatedly loading the entire expanded list; off-screen cards neither request images nor refresh texture recency. Scrolling loads newly visible artwork, and evicted images can still be restored from the disk cache. Full-resolution gallery images retain their separate two-image cache.

The report wizard uses the website's Font Awesome icons for start answers, performance, problem categories, system information, and Back/Next navigation. Answer text retains the normal text font, and problem cards use amber accents. Font Awesome Free 6.4 does not include the web's `fa-snail`; low performance uses the bundled hourglass instead of a missing glyph.

Game details now include version/kind/status, age ratings, languages and multiplayer information; approved useful links, similar-game cover cards, store links, prices, discounts, historical lows and offers; and full anti-cheat notes and references. Reports show their public author or anonymous fallback, date, survey answers, issue icons, vote totals, Winetricks and system specifications; additional hardware details are expandable. Rating/launcher/runner filters apply to the loaded reports, with explicit loaded counts rather than claiming a complete database-wide breakdown. Suggest/edit and vote/comment actions open the matching website page.

Articles and guides in Related & media use responsive cover cards with titles, excerpts and guide metadata. Clicking the cover or title opens the website page. Optional API `cover` fields preserve compatibility with older payloads. Uploaded images are accepted only on PenguinDB's `post-cover` and `guide-cover` routes at the configured API origin or the production HTTPS origin; external Wowhead covers additionally allow only HTTPS `wow.zamimg.com/uploads/blog/images/` URLs. Other image restrictions, disabled redirects and bounded downloads remain unchanged.

Related-game cards keep expansion/mod/remake and other type labels inside their footers. The labels do not occupy separate grid columns or push later cards outside the viewport, and clicking a label opens its own game. Catalogue cards without a type keep their existing layout.

Variants and mods use game cards; screenshots and videos have clickable preview cards. Both use the website-style dark modal gallery with a counter/caption, wraparound arrows, Left/Right keyboard navigation and a horizontally scrollable thumbnail strip. Each tab retains its own media group, as on the website. Close, X, Escape or a backdrop click dismisses the gallery; background controls are blocked. Screenshots retain their aspect ratio. YouTube videos play inside the gallery through libmpv's OpenGL render API, with Play/Pause (Space), Replay, seeking and volume controls. Switching media, changing pages or closing the gallery stops playback; closing the app frees the renderer before destroying the player. An explicit button opens the original in a browser. Media reuse the bounded image cache, HTTPS/host validation, disabled redirects and download/decode limits. YouTube thumbnails additionally allow only `i.ytimg.com/vi/` and `/vi_webp/`; unsupported or oversized images show a labelled fallback and can still be opened externally. Game detail, extras and report GETs revalidate their cached data online, retaining the existing offline fallback. These additions require the expanded game-detail API on the server; older payloads remain readable.

Embedded video playback requires `mpv-libs` and `yt-dlp` on Fedora, `libmpv2` (or `libmpv1` on older Ubuntu) and `yt-dlp` on Debian/Ubuntu, or `mpv` and `yt-dlp` on Arch/CachyOS. Keep yt-dlp current; a supported JavaScript runtime such as Deno is recommended for YouTube extraction. These are runtime requirements for `make dev` and AppImage as well. Missing libraries, unsupported video URLs and playback failures are shown in the gallery, not silently replaced by a browser launch. Native packages declare the runtime dependencies; Flatpak bundles pinned libmpv/renderer/Lua dependencies, yt-dlp and Deno, and grants audio access. The native player loads only canonical HTTPS YouTube video IDs, without playlists, user mpv configuration, user scripts, credentials or shell command interpolation.

The gallery uses a full-width timeline and a compact icon control panel with playback time and volume. Screenshot decoding is separate from card thumbnails: it preserves the source resolution up to 4096 pixels per side, with a 16 MiB download limit, bounded decoding and a two-image cache released on close. Card thumbnails remain small. Video decoding prefers VA-API with software fallback rather than probing CUDA/NVIDIA libraries.

Requirement tiles use measured equal heights and bottom-aligned system details. Wide layouts place platform tabs next to the heading and comparison controls next to the tier tabs. System summary cards are capped at 420 px, are clickable as a whole and show three CPU/GPU/RAM status segments, colored grade badges and hover explanations; unknown segments stay neutral. Cards have subtle result-colored gradient glows and animated hover borders. Tile headers and system verdicts use check, warning, cross or question icons; warning colors distinguish slightly below/below from far below. Hovering a requirement highlights its matching summary rows and segments. Hover animations settle after 160 ms without continuous idle repainting.

Requirement focus also mirrors the web: the hovered tile lifts 4 px, scales to 103% and receives a sky-blue outline and glow, while the other tiles fade to 45% opacity. These transitions settle in 200–250 ms without moving the grid or its hit targets. Status icons and grade badges show a help cursor; summary-card selection remains clickable without overriding that cursor.

CPU/GPU/RAM highlighting is bidirectional: hovering a requirement tile, a system row or a performance segment highlights the corresponding tile and matching rows and segments in every system. The shared hover is resolved in the same frame and clears on pointer exit; unknown performance bars remain neutral.

System names, hardware values and fit-grade badges support drag-to-select and Ctrl+C. Dragging text does not select another system. Click a system's title or the empty card area to select it; selectable text keeps its text cursor, and status-icon tooltips take precedence over the card's selection hint.

The game detail's Where to buy section shows store names without affiliate badges; destination URLs are unchanged.

System requirements mirror the website's platform and Minimum/Recommended tabs, source caption and responsive OS/CPU/RAM/GPU/storage tiles with Font Awesome icons. Linux is selected first when available. The current computer and all saved account system profiles are compared through the existing `/games/<slug>/requirements-check` API, using the same benchmark/estimate rules as the website. Select a system for tile details; all systems also have summary cards, CPU/GPU/RAM checks, Far below–Ultra grades and explanations, plus integrated/dedicated GPU details where provided. Unknown parts are not shown as passing, missing detected RAM is not sent as zero, and request/profile errors are explicit. Refresh comparison re-detects hardware and reloads profiles; stale results cannot replace a newly opened game's checks. Account profiles require sign-in, but the current computer can be compared anonymously. Comparison posts send only the hardware fields needed by the API and are not cached. Suggest requirements opens the corresponding website form.

### Shared runners

On first launch, the app offers to enable shared runners and import existing copies; choosing later leaves sharing disabled and the wizard accessible from Runners. Enabling sharing again opens the wizard. When enabled, selecting the shared installation folder uses `$XDG_DATA_HOME/penguindb/runners` (normally `~/.local/share/penguindb/runners`) and links compatible detected launchers; other selected folders receive independent installs. In Flatpak, the host-visible default is `~/.local/share/penguindb/runners` so native Steam can use the same files. Disabling sharing offers to retain existing links or replace them with verified independent copies; the shared originals remain. New installs then go to one selected launcher.

Close games and launchers before migration. Choose the source when several copies have the same kind and name. An existing shared copy is never overwritten; other original copies are left untouched. After copying and verifying, the selected original is atomically replaced by a link, and its original directory remains as a hidden `.penguindb-backup-*` beside the link. Backups use disk space: remove them manually only after closing the launcher and checking the shared copy. Absolute links and links pointing outside a runner cannot be safely relocated and are rejected. Errors and backup paths are displayed; reopen the wizard to retry.

During migration, the wizard shows an activity indicator, an estimated progress bar and a live log of copying, verification and launcher linking. The dialog stays inside the main window and scrolls long content; scan warnings and result details have separate expandable lists. Progress counts completed file operations rather than bytes, so large files may take longer; the log remains visible with the results.

File verification uses heap-backed comparison buffers so nested runner directories do not accumulate large buffers on the worker thread's stack. After an interrupted migration, rescan before retrying; do not delete shared copies or hidden backups until their contents have been checked.

Flatpak launchers may need access to the shared folder. In a native app install, the optional Flatpak checkbox grants detected compatible apps persistent per-user read-only access via `flatpak override`. The Flatpak build cannot change another app's host permissions; configure those manually with Flatseal or `flatpak override`. Permission failures are shown as warnings. Remove a launcher link to disconnect only that launcher. Removing a runner from the shared store deletes its detected launcher links and the shared copy after confirmation.

Settings shows the shared runner folder and allows changing it by typing a path or using the app's folder browser to select or create an empty folder. Moving copies and verifies the contents, leaves a backup beside the old folder and replaces the old path with a link to keep existing launcher links working; retain this old-path link. A nonempty folder cannot be changed without moving its contents. The destination must be empty or a new path with an existing parent folder. Existing Flatpak launcher links require explicit permission for the new path.

The app's file and folder picker is also used for installers, game programs and custom launchers. Runner usage shows detected installed games and, separately, Bottles environments; shared links are aggregated by their actual target. Counts are a lower bound: not every launcher default or custom command can be resolved, and native Steam games are not assumed to use Proton. Inspect usage before uninstalling.

Steam usage includes the default compatibility tool as well as explicit per-game assignments. Installed Windows-only games inherit that default, using Steam's local app-info cache (formats 27–29); Windows platform overrides in manifests also apply across Steam libraries. Explicit selections, including an empty selection, take precedence. Linux-native games are excluded unless forced to Windows. Missing or unreadable platform metadata is reported as a warning rather than guessing, and the default marker remains visible even when no game count can be established.

Steam compatibility tool identifiers come from their manifests. A `Latest` alias is associated with an installed Proton version only when their full version metadata matches, regardless of architecture suffixes or renamed folders; detected usage includes games using matching separate alias copies, which are not removed when the version is uninstalled. The Steam-default summary shows the selected tool and its actual installed version even when no matching standalone release is installed. “Newest release” marks the newest available download, not necessarily the installed alias version. Runner scans are cached in memory for five minutes and release lists use the API cache. Refresh clears the desktop caches and scans again; the server may still return its own cached release list. Runner changes made in the app also trigger a new scan. Release lists are paginated and can be filtered to versions installed in the selected folder. Changelog displays database-synced release notes with Markdown formatting when the API provides the rendered HTML.

GE-Proton installs refresh `Proton-GE Latest` to the newest installed build in the selected folder, ordered by numeric major and release numbers. Installing an older build never downgrades a newer alias. To synchronize existing installations without another download, use **Update Latest** and confirm after closing games and launchers. The alias remains an independent verified copy with its existing Steam tool identifier, so Steam's selected default does not change. Replacement is atomic and the previous copy is retained in a hidden `.penguindb-latest-backup-*` directory; copies and backups need additional disk space. Removing a versioned folder does not break the independent alias. Shared installations create missing Latest links for detected compatible launchers and retain existing shared links; launcher-owned copies are kept and reported rather than overwritten. This automatic policy currently applies only to GE-Proton, not other runner families. No runner files are changed during read-only scans or Refresh.

For matched installed versions in the selected folder, Verify downloads the available release archive and compares its extracted contents and permissions to the installed files; it is not a signature check. Reinstall also downloads that archive and keeps the original as a hidden backup. Close games and launchers before reinstalling. Versions without a matching available release cannot be verified this way.

### Gaming tools

The Gaming tools wizard groups GameMode, MangoHud, Gamescope, Goverlay, vkBasalt, nvtop, CoreCtrl, LACT, Protontricks and OBS VkCapture by purpose under Gaming, Monitoring & GPU, and Other tabs. Selections persist across tabs and are shown together for review. It uses the Fedora, Debian/Ubuntu or Arch-family package manager (including CachyOS) after confirmation and polkit authentication (`pkexec`). Package availability depends on the distribution and enabled repositories. For example, Fedora's LACT package requires its COPR repository or a manually installed upstream RPM, while OBS VkCapture may require manual installation. The wizard does not add repositories. Immutable and unsupported systems require manual installation. This manages host packages only; Flatpak launchers, Flatpak OBS and 32-bit games may need additional setup. LACT needs its service configured separately; GPU tuning with LACT or CoreCtrl can cause instability. GameMode, MangoHud, Gamescope and OBS Game Capture can be enabled in an Environment profile; vkBasalt needs separate configuration.

The wizard can reinstall packages and check for updates. Fedora checks refresh repository metadata; Debian/Ubuntu and Arch-family (including CachyOS) checks use existing package metadata, which may be stale. On Debian/Ubuntu, refresh it with the system package manager. On Arch-family systems, refresh package databases only as part of a full system upgrade outside PenguinDB to avoid partial upgrades; reinstalling is blocked when the local databases show an update or the package is outside configured repositories. The wizard does not manage AUR packages or add repositories.

</details>

## Security and dependencies

The Security workflow scans all available branch/tag history with the existing redacted `scripts/check-secrets.sh` and audits `Cargo.lock` against RustSec advisories on pushes, pull requests, weekly schedules and manual runs. It has read-only repository permissions and immutable action references. Dependabot proposes weekly Cargo and GitHub Actions updates; updates are not merged automatically.

Run the same dependency check locally:

```bash
cargo install cargo-audit --locked --version 0.23.0
cargo audit --file Cargo.lock
```

Before publishing changes or releases, fetch all branches/tags and use a non-shallow clone for a local history scan (`bash scripts/check-secrets.sh`, with Gitleaks 8.30.1 installed). This only covers locally available history, not deleted/unfetched remote refs or uncommitted files. Rotate any genuine exposed credentials even if they have since been removed. Do not disclose credentials or exploitable vulnerability details in a public issue; use GitHub's private vulnerability reporting if available. GitHub secret scanning, push protection and private vulnerability reporting are repository settings; adding a workflow does not enable them.

## Releases and updates

Maintainers can run `make release V=x.y.z` (replace `x.y.z` with the intended new version): it bumps the Cargo version and lockfile, commits, tags `vx.y.z` and pushes. This publishes a release; it is not a local build command. Pushing a tag runs [.github/workflows/release.yml](.github/workflows/release.yml), which builds the native AppImage, deb, per-distribution RPM, Arch package and Flatpak bundle. The pacman package also supports CachyOS. Install updates with the package manager or by downloading a new package; Flatpak bundles and AppImages must be updated manually. Existing Tauri/webview installs cannot update themselves into the native app; install the matching native package manually. On SteamOS, install the Flatpak bundle with `flatpak install --user ./PenguinDB_<version>_x86_64.flatpak`; install newer bundles manually from the same page. Its runner manager uses the host-visible `~/.local/share/penguindb/runners` folder and can see Steam libraries in the home directory and `/run/media` (including the Deck's SD card). The app needs home, `/run/media`, and supported launchers' Flatpak data directories to manage those files. When applying settings to Steam, close it manually first and restart it after; the sandbox cannot inspect or restart host Steam. Flatpak gaming-tool installation is disabled because it cannot safely manage host packages. Release tags must match the Cargo package version.

Container RPM jobs use Bash with pipeline failure checking and trust only their
checkout path for Git source archiving. An archive failure stops the job before
`rpmbuild` can attempt to unpack an empty source tarball.

The source and release packages are public. Users can download directly from
[GitHub Releases](https://github.com/JanGalek/penguindb-desktop/releases) without
repository access or a GitHub token, or use the website's
[download page](https://penguindb.jangalek.dev/download).
[Nightly builds](https://github.com/JanGalek/penguindb-desktop/releases/tag/nightly)
are prereleases for testing and do not update themselves.

Fedora COPR packaging, optional GitHub Actions publishing, and the complete release procedure are documented in [packaging/COPR.md](packaging/COPR.md). Releases scan available Git history for potential secrets before publishing. COPR publishing is disabled until explicitly configured. Published COPR source RPMs include the application's source and bundled dependencies. COPR builds use DNF for updates.

## License

PenguinDB Desktop is released under the [MIT License](LICENSE).
Bundled Font Awesome Free fonts have their own
[SIL Open Font License 1.1 notice](assets/fonts/fontawesome-OFL.txt).
Game artwork, videos and other third-party content are not covered by the
application's MIT license.
