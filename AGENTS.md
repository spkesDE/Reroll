# Reroll development guide

Reroll is a Windows Tauri 2 companion for ARAM Mayhem. The fork starts at upstream commit `4640389` (1.4.2). Keep upstream copyright, MIT license, and third-party notices.

- Use Rust for local client access, screen recognition, placement, persistence, and provider I/O. Use Vue 3, TypeScript, Vite, generated routes, and shared UI components for presentation.
- Preserve the existing `mayhem-core`, `mayhem-vision`, `league-api`, and `static-data` implementations where possible. Do not add process memory access, injection, simulated input, game automation, accounts or telemetry.
- Keep game modes, patch, source, and data freshness explicit. Do not fill missing numbers from another queue or invent endpoints. Observe provider terms and Riot policies documented in `docs/providers.md`.
- Prefer locally cached inputs during play. Read only the visible/current local player's data and disclose missing results. Build recommendations must offer choices, and augment win rates or derived win-rate rankings must not be displayed.
- SQLite belongs to the local app data directory. Keep migrations additive and transactional; retain old cache until a replacement is validated.
- Before changing Rust/frontend contracts, update corresponding types and tests. Run `pnpm lint`, `pnpm --filter desktop build`, `cargo fmt --all -- --check`, and `cargo test --workspace`.
- Release only signed artifacts from this fork with its own updater signing key. Never commit secrets, local databases, or raw screenshots from users.
