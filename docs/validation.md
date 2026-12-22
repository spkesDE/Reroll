# Validation and release

## Local verification

- `pnpm --filter desktop build`, Vue/TypeScript type checking, ESLint and Prettier formatting pass.
- `cargo fmt --all -- --check` and `cargo clippy --workspace --all-targets --locked -- -D warnings` pass.
- The full Rust workspace test suite passes. The desktop tests cover the full-width overlay anchors, icon cache, sanitized frequency rows, real three- and four-card screenshot fixtures and anvil recognition. Inherited measurement tools are intentionally marked ignored.
- Both production-bundle Vue webviews rendered in a browser test with a mock Tauri IPC snapshot. An overlay composite against the upstream 1920x1080 card screenshot confirmed that the full-width labels sit immediately above the card frames, clear of the card contents and reroll buttons, with augment icons, sample sizes, popularity ranks and stage frequencies. The side list was removed. Demo values are synthetic.
- The OP.GG Mayhem table and build-page structure were checked against public patch 16.24 pages. Parser tests check the mode and patch markers, rank-only data, missing rates and published item IDs.

A live-client end-to-end session is still needed to verify real match recording, actual game-window placement at all target resolutions and language variants, and the installer update path. Provider permissions and Riot product registration/review must be resolved ahead of distribution to players.

## Release workflow

The fork's updater configuration points to `spkesDE/Reroll` GitHub Releases. Its signing key is independent from upstream. The private key and password are configured as `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`. Keep the private key and password backup outside Git.

The `CI` workflow runs formatting, type checking, Clippy, tests and frontend builds. The `Release` workflow verifies the version, calls CI, builds the NSIS installer and portable archive and uploads the signed updater JSON to a draft release. The portable zip is signed too and listed in that JSON as `windows-x86_64-portable`. When ready for public distribution, review and publish that draft manually. `pnpm bump <version>` updates the three app version declarations and Cargo.lock together. Installed and portable copies check the latest published release and verify its signature before installing at the user's request. A portable copy swaps its executable, keeps `data` and restarts; copies up to 2.0.3 predate this and need one manual replacement.
