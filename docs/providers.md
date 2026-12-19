# Provider investigation

Reviewed 2026-12-19. Reroll supports ARAM: Mayhem only, including static recognition for the Classic-ish variant. Provider capabilities stay explicit and never fall back to ordinary ARAM or Summoner's Rift.

| Provider | Verified interface | Coverage and permission |
| --- | --- | --- |
| ARAMKit | Upstream crawler uses `https://data.aramkit.com` with versioned `stats/all/champion-rankings.json`, `augment-rankings.json`, `champion-details/{id}.json`. The existing tracker consumes `/v1/dataset`, `/v1/anvils`, and `/v1/damage` on `https://mayhemcache.drawyoursword.lol`. | Mayhem samples. The upstream service records permission for its own crawler. ARAMKit's terms restrict burdensome automation and do not provide a general redistribution license. Reroll uses the upstream distribution contract and identifies itself, with no direct bulk crawling. Confirm permission with the service operator before public distribution. |
| OP.GG | Public `https://op.gg/lol/modes/aram-mayhem` contains an embedded champion table with `isAramMayhem: true` and a global patch query. `https://op.gg/lol/modes/aram-mayhem/poppy/build` publishes core item paths in an HTML table. | On patch 16.24, the Mayhem champion table contains rank and tier only. Core items are published without outcome or pick rates. Reroll presents these values as published and leaves missing rates/balance modifiers empty. There is no documented public third-party JSON API. OP.GG's help center allows reasonable crawling with attribution, subject to service stability and terms. |
| CommunityDragon | `https://raw.communitydragon.org/latest/content-metadata.json`, pinned `plugins/rcp-be-lol-game-data/global/{locale}/v1/augment-lists.json`, `cherry-augments.json`, `champion-summary.json`, and `items.json`. | Static metadata, augment display tags, localized names and Mayhem pool membership. Game asset icons are cached by patch during idle periods and read from local storage for the overlay. No competitive outcome samples. CommunityDragon code/assets have separate ownership and Riot IP rules apply. |

OP.GG also publishes a Classic-ish page at `/lol/modes/aram-mayhem-classic`; its table includes incomplete champion rows on the checked patch. Reroll does not substitute these or ordinary ARAM results into the primary Mayhem mode. Classic-ish receives its own static recognition vocabulary.

## Normalization and availability

The shared champion table carries source, mode, patch, freshness, optional rates and sample counts. Automatic selection prefers ARAMKit's current-patch table, falls back to OP.GG's current-patch Mayhem table, then uses a same-mode cached table with a freshness warning. ARAMKit data is used for augment pick-frequency, anvil and archetype features only when the mode/provider and patch match. OP.GG's separate manual build guide is cached by mode, patch and champion.

The OP.GG adapter reads the public page's embedded JSON, checks the `isAramMayhem` marker, global patch, and expected page identity. The build adapter validates its canonical URL and Mayhem patch and reads published item IDs. Shape changes fail closed. Requests for the global table are limited to daily refresh or a one-hour retry window. Individual guide loads are explicit, cached, and separated by at least 30 seconds. Damage profiles are fetched from the existing normalized service in batches of no more than ten champion IDs during idle periods and retained by patch, independently of any live match. Enemy composition is computed locally from them.

The augment overlay calculates champion-specific popularity across the full Mayhem catalogue, including silver, gold and prismatic augments. Each augment's recorded selections are counted once, using the provider's pooled champion sample where present or its per-offer samples summed once per offer. Pick share is the fraction of all recorded selections for that champion. The S/A/B/C/D colors indicate selection-frequency percentiles (top 10%, next 20%, next 30%, next 20%, remaining 20%). Equal counts share a rank. The rank denominator is the complete catalogue in the bundle; the badge also reports the smaller ranked population when data is missing. Unobserved and global-only rows receive no champion rank. No requests are needed during play.

## Riot policy

Riot describes the LCU as a local, unsupported API requiring disclosure at registration; the Live Client Data API is documented. Product registration and review apply to free apps too. The published League policy prohibits augment win-rate displays across sites, apps, and overlays; Reroll omits both those rates and their derived ratings from the frontend. The local OCR and player-confirmed selection notebook supply static category context. No automated choice or private match data transfer occurs.

## References

- https://aramkit.com/terms
- https://github.com/Sygnano/aram-mayhem-tracker/blob/main/service/README.md
- https://help.op.gg/hc/en-us/articles/31091405109401-Can-I-use-OP-GG-data
- https://op.gg/lol/modes/aram-mayhem
- https://op.gg/lol/modes/aram-mayhem/poppy/build
- https://op.gg/lol/modes/aram-mayhem-classic
- https://help.op.gg/hc/en-us/articles/60909599637657-How-to-Check-ARAM-Mayhem-Match-History
- https://github.com/CommunityDragon/Docs/blob/master/assets.md
- https://developer.riotgames.com/docs/lol
- https://developer.riotgames.com/policies/general
- https://support-developer.riotgames.com/hc/en-us/articles/22698698001939-League-of-Legends
