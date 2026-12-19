# Reroll

Reroll is a free, open-source Windows companion for **League of Legends ARAM: Mayhem**. It uses Tauri 2, Rust, Vue 3 and SQLite. It is a fork of [Sygnano's ARAM Mayhem Tracker](https://github.com/Sygnano/aram-mayhem-tracker), based on upstream 1.4.2 (commit `4640389`).

## Screenshots

Taken from the browser-only demo mode (`pnpm --filter desktop dev`, then open `http://localhost:16050/?scene=items`), with sample data.

<table>
  <tr>
    <th width="50%">Main window</th>
    <th width="50%">Item build</th>
  </tr>
  <tr>
    <td valign="top" align="center">
      <img src="docs/screenshots/main-window.png" alt="Main window: status, detected champion with a search to override it, overlay and app settings" width="300">
    </td>
    <td valign="top" align="center">
      <img src="docs/screenshots/overlay-item-build.png" alt="Item build panel with the next core item, core path, boots, situational items and other paths" width="300">
      <br><br>
      <img src="docs/screenshots/overlay-item-build-compact.png" alt="Compact item build: the core items as an icon strip" width="46">
      <br><sub>Compact mode: the core items only</sub>
    </td>
  </tr>
  <tr>
    <td valign="top">Status, the detected champion with a search to pick another, and the overlay and app settings. Everything else is one click away.</td>
    <td valign="top">Shown while you can shop (dead or in the first minute), or all match: your inventory against the champion's Mayhem build paths, with the next core item, and boots and situational items marked against the enemy's damage. Hold Alt + Caps Lock in game to drag it; the place is remembered.</td>
  </tr>
</table>

**Augment offer.** A compact header above each card: pick rank, share and picks from ARAMKit, a popularity tier and the offer's most-picked card.

<img src="docs/screenshots/overlay-augments.png" alt="Augment headers above three offered cards" width="800">

**Stat anvil.** The hand-authored ranking of the offered shards for the champion's group.

<img src="docs/screenshots/overlay-stat-anvil.png" alt="Stat anvil headers with their ranks" width="780">

## Features

- Detects the League client, Mayhem champion selection and in-game offers automatically.
- Recognizes augment and Stat Anvil cards locally using the upstream PaddleOCR-based vision pipeline.
- Displays mode-specific champion ranks, full-width augment headers with localized icons, champion-specific pick share, full-catalogue popularity rank, color-coded selection-frequency tiers and sample sizes, plus static augment categories. A notebook lets you confirm selections and highlights shared categories on later offers.
- Presents Mayhem build archetypes, core and situational items, and enemy damage context from cached champion profiles. Item sets can be exported for manual import in League.
- Shows an in-game item build panel while you can shop, or all match: the next core item for your inventory, boots and situational items against the enemy's damage, and the other build paths as choices. A compact mode shows only the core items as an icon strip, and Alt + Caps Lock lets you drag it.
- A compact main window with the connection and game status, the detected champion with a searchable override for every champion of the patch, and the overlay and app settings.
- Records observed Mayhem matches, K/D/A and known outcomes to local SQLite. The recorder can only track matches while Reroll is running.
- Supports configurable compact overlays directly above the detected cards, opacity, scale, position, system tray, optional Windows startup and signed app updates.

## Data sources

| Source | Available data |
| --- | --- |
| ARAMKit, via the upstream normalized dataset service | Mayhem champion statistics, augment pick frequency, item builds and hand-authored anvil ranks |
| OP.GG public Mayhem pages | Mayhem champion tier/rank and published core item paths. Rates and balance modifiers are displayed only when explicitly available. |
| CommunityDragon | Patch-specific, localized champion/item/augment metadata and categories |

Automatic selection prefers a current ARAMKit table and falls back to the same-mode OP.GG table and cached data. ARAMKit-specific features require its dataset. Classic-ish augment recognition continues to use its distinct CommunityDragon pool. Mode-specific statistics are unavailable when a matching dataset is absent. Standard ARAM statistics and records are outside Reroll's scope.

## Installation and development

Windows 10 or 11 (64-bit), WebView2, Rust via rustup and Node.js 22+ with pnpm. Run from the repository root:

```powershell
pnpm install --frozen-lockfile
pnpm dev
```

For checks:

```powershell
pnpm --filter desktop build
pnpm lint
pnpm format:check
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

The overlay supports borderless and windowed League, and OCR coverage depends on the existing Latin/Chinese recognition model. Use Diagnostics to see the last OCR pass, detected client and data status. Builds can be previewed even when League is closed once the associated dataset is cached.

## Privacy and game integrity

Reroll uses local League Client endpoints and the documented Live Client Data interface. The local League Client API is not officially supported for third-party software. The screen reader captures small card areas locally while Mayhem is running. It never uploads screenshots, account data, match records or the enemy roster. There are no accounts, advertisements or telemetry. No automated game acceptance, champion swapping, item-set replacement, memory reading, injection or game input simulation happens in the application.

Data requests use a patch-aware local cache, with idle refresh and backoff. Reroll displays pick frequency and static category context for augments in accordance with Riot's published restrictions on augment win-rate displays. Choices remain with the player. A release to players requires registration and review by Riot and verification of provider permissions.

## Releases

GitHub Actions runs linting, formatting, Clippy and tests. The release workflow packages the Windows installer and a portable zip and creates a draft release with signed updater metadata, using the fork's own key and GitHub Releases feed. Installed copies check for signed releases, and installation is user-initiated. Portable copies open the release page.

To release a new version:

1. Run `pnpm bump <version>` (for example `pnpm bump 2.0.3`). It sets the version in `tauri.conf.json`, `package.json`, `Cargo.toml` and `Cargo.lock`.
2. Commit and push to `main`. The Release workflow runs CI, builds and signs the installer and the portable zip, and creates a **draft** release `v<version>`.
3. Check the draft on GitHub and publish it. Only then does GitHub create the tag, and installed copies see the update.

The repository needs the secrets `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`. A push without a new version does not build a release. To rebuild an unpublished version, delete its draft and run the Release workflow by hand.

Local data lives under `%LOCALAPPDATA%\com.spkesde.reroll` or the portable copy's `data` directory. The old upstream application uses a different identifier. Legacy dataset folders are readable until replaced by a validated SQLite dataset.

See the [technical roadmap](docs/roadmap.md), [provider investigation](docs/providers.md), and [architecture](docs/architecture.md) for details.

## License and attribution

MIT license. Upstream copyright and [third-party notices](THIRD_PARTY_NOTICES.md) are preserved. ARAMKit, OP.GG and CommunityDragon own their respective services and data products. Riot Games owns its game assets and associated properties.

Reroll is not endorsed by Riot Games and does not reflect the views or opinions of Riot Games or anyone officially involved in producing or managing Riot Games properties. Riot Games and all associated properties are trademarks or registered trademarks of Riot Games, Inc.
