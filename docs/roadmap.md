# Migration roadmap

## Upstream audit

The fork is based on upstream 1.4.2 (`4640389`). The Rust workspace already contains the Windows capture/OCR pipeline (PaddleOCR), card and anvil detection, LCU discovery and clients, Live Client polling, engine state and snapshots, champion-select geometry, item-set generation, tray/autostart, and signed Tauri updates. The React frontend has two webviews and renders Rust snapshots. The separate Node service normalizes ARAMKit data into a ETag-enabled patch dataset; it is not needed to compile the desktop executable.

Current gaps: the desktop stores a split JSON dataset and static files, uses one Mayhem statistics source for all ARAM champ select, and sends enemy IDs to a remote service after play begins. Legacy automatic ready accept/armed bench swapping and destructive item-set replacement conflict with the new no-automation requirement. Upstream augment delta, tier, and win-rate displays conflict with Riot's published augment policy. Its update endpoint and trusted signing key belong to upstream.

## Implementation order

1. Establish provenance, provider research, and policy boundaries before modifying application behavior.
2. Port both windows to Vue 3, keeping Tauri command/event names and backend layout coordinates. Use generated file-based routes and component/composable auto-imports. Redesign the desktop and overlay independently.
3. Close legacy automation and cross-mode gaps, retain manual decision support, and make data freshness/availability visible. Make overlay controls persistent.
4. Add provider contracts, mode-specific caches and source selection. Reuse the existing ARAMKit distribution contract and CommunityDragon data adapter. OP.GG integration uses its verified public Mayhem page and keeps missing rates unavailable.
5. Migrate persistent statistical data to SQLite and record completed/observed local matches through the local APIs. Keep network traffic deferred until idle.
6. Add policy-compatible build and augment interaction guidance, static balance data where verified, history and statistics views. Verify all unavailable data states.
7. Run frontend and Rust checks, retain CI, configure fork-specific signed GitHub Releases, document the live-client verification and provider limitations.

## Release acceptance

Both windows compile and render. Real-client smoke tests cover Mayhem queue detection, OCR including 3/4 cards and localization, tray/autostart, overlay scaling/visibility, stale and unavailable data, and match completion. Registered product and review with Riot are necessary for player distribution. Provider permissions and sharing terms must be validated for this fork.
