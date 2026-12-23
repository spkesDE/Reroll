# Provider investigation

Reviewed 2026-12-19. Reroll supports ARAM: Mayhem only, including static recognition for the Classic-ish variant. Provider capabilities stay explicit and never fall back to ordinary ARAM or Summoner's Rift.

| Provider | Verified interface | Coverage and permission |
| --- | --- | --- |
| ARAMKit | Upstream crawler uses `https://data.aramkit.com` with versioned `stats/all/champion-rankings.json`, `augment-rankings.json`, `champion-details/{id}.json`. The existing tracker consumes `/v1/dataset`, `/v1/anvils`, and `/v1/damage` on `https://mayhemcache.drawyoursword.lol`. | Mayhem samples. The upstream service records permission for its own crawler. ARAMKit's terms restrict burdensome automation and do not provide a general redistribution license. Reroll uses the upstream distribution contract and identifies itself, with no direct bulk crawling. Confirm permission with the service operator before public distribution. |
| OP.GG | Public `https://op.gg/lol/modes/aram-mayhem` contains an embedded champion table with `isAramMayhem: true` and a global patch query. `https://op.gg/lol/modes/aram-mayhem/poppy/build` publishes core item paths in an HTML table, and `/poppy/augments` embeds the champion's augment table (checked 2026-12-22). | On patch 16.24, the Mayhem champion table contains rank and tier only. Core items are published without outcome or pick rates. The augment table's `popular` is each augment's share of the champion's picks in percent (218 rows adding up to 99.95 for Poppy, IDs matching CommunityDragon's). Its `tier` and `performance` are treated as outcome-based and are neither read nor stored. Reroll presents these values as published and leaves missing rates/balance modifiers empty. There is no documented public third-party JSON API. OP.GG's help center allows reasonable crawling with attribution, subject to service stability and terms. |
| CommunityDragon | `https://raw.communitydragon.org/latest/content-metadata.json`, pinned `plugins/rcp-be-lol-game-data/global/{locale}/v1/augment-lists.json`, `cherry-augments.json`, `champion-summary.json`, and `items.json`. | Static metadata, augment display tags, localized names and Mayhem pool membership. Game asset icons are cached by patch during idle periods and read from local storage for the overlay. No competitive outcome samples. CommunityDragon code/assets have separate ownership and Riot IP rules apply. |

OP.GG also publishes a Classic-ish page at `/lol/modes/aram-mayhem-classic`; its table includes incomplete champion rows on the checked patch. Reroll does not substitute these or ordinary ARAM results into the primary Mayhem mode. Classic-ish receives its own static recognition vocabulary.

## Normalization and availability

The shared champion table carries source, mode, patch, freshness, optional rates and sample counts. Automatic selection prefers ARAMKit's current-patch table, falls back to OP.GG's current-patch Mayhem table, then uses a same-mode cached table with a freshness warning. ARAMKit data is used for augment pick-frequency, anvil and archetype features only when the mode/provider and patch match. OP.GG's separate manual build guide is cached by mode, patch and champion.

The OP.GG adapter reads the public page's embedded JSON, checks the `isAramMayhem` marker, global patch, and expected page identity. The build adapter validates its canonical URL and Mayhem patch and reads published item IDs. Shape changes fail closed. Requests for the global table are limited to daily refresh or a one-hour retry window. The current champion's build and augment pages are read once per patch, outside a game and after the champion has been the same for three seconds, only when a chosen source needs them; any other champion's guide loads on request. All are cached, and requests are at least five seconds apart. Damage profiles are fetched from the existing normalized service in batches of no more than ten champion IDs during idle periods and retained by patch, independently of any live match. Enemy composition is computed locally from them.

The augment overlay calculates champion-specific popularity across the full Mayhem catalogue, including silver, gold and prismatic augments. Each augment's recorded selections are counted once, using the provider's pooled champion sample where present or its per-offer samples summed once per offer. Pick share is the fraction of all recorded selections for that champion. The S/A/B/C/D colors indicate selection-frequency percentiles (top 10%, next 20%, next 30%, next 20%, remaining 20%). Equal counts share a rank. The rank denominator is the complete catalogue in the bundle; the badge also reports the smaller ranked population when data is missing. Unobserved and global-only rows receive no champion rank. No requests are needed during play.

Each augment panel's subtitle describes its pick tier in popularity terms only (S "Top pick" down to D "Rarely picked"). The "Most picked" chip marks the card with the highest champion pick share in the offer, only when at least two cards have a non-low sample and there is no tie; it says nothing about performance. Panels keep the rank, ranked-population, low-sample and source disclosures visible, because the click-through overlay cannot show tooltips.

## Choosing the sources

Champion tiers, augment numbers and item build paths each have their own source in settings: Automatic, ARAMKit, OP.GG or Off. Automatic uses ARAMKit for tiers and augments and OP.GG when ARAMKit has nothing for the patch; for builds it offers both providers' paths. A settings file from before the split applies its one source to all three. OP.GG's augment numbers are shares without sample counts, so the overlay leaves the count out, and an augment at 0.00% has no rank. The source shown on each panel is the one its numbers are from. Stat anvil rankings exist only in ARAMKit's dataset and follow the augment source.

## Stat anvil shard names

The stat anvil card names the screen reader matches come from the caching service's `/v1/anvils`. When it has none (16.23 and 16.24: CommunityDragon renamed the bin the shards live in, and the deployed service does not know the new path yet), the app reads the same documents from CommunityDragon itself: the shard bin (`game/maps/modespecificdata/statanvils.bin.json`, then the two older places) and the locale's `lol.stringtable.json`, about 32 MB, fetched compressed. Only the built list of 34 shards is kept, in the cache per patch and locale; the string table is not stored. This happens outside a game; during one only a cached list is used. The list only names cards for recognition: the anvil rankings still come from the downloaded dataset, and Diagnostics shows which source the shard list came from.

## In-game item build panel

The item build panel reads only local inputs during play: the locked champion's ARAMKit Mayhem build paths already cached from the dataset at lock-in, the local player's own inventory from the Live Client Data API (no other player's items), the tags of the augments the player confirmed, and the cached enemy damage split. Every archetype in the data is offered as a choice (up to three), ordered by core items already owned, then confirmed-augment category fit, then the provider's order. OP.GG's core paths, when the build source includes them, are further choices with no rates, boots or situational items; one that ARAMKit already offers is not repeated. The player can make any path the main one, with the selector on the panel while Alt + Caps Lock is held or on the Builds page; it stays until the match ends, and *Auto* goes back to the order above. The first unowned core item is marked as next. Situational items whose categories match a clear enemy damage lead (armor, magic resist, or health against true damage) are listed first. Rates shown are the published archetype pick rate and game count; no item or augment win rates are displayed. Item IDs match exactly; an ID missing from the patch catalogue is shown by ID. Item icons are CommunityDragon's patch-pinned `items.json` icon paths, cached for the locked champion's build while idle (champ select) and read from disk in game.

The panel appears over the game only while the player is dead or in the opening seconds, the times items can be bought, and it can be turned off in settings. Any visible overlay makes Windows compose the borderless game with the desktop, so it is hidden the rest of the match.

The match prompt is text for the clipboard, built locally when the player clicks *Copy match for AI*. It holds the local player's champion, level, gold, K/D/A, items and confirmed augments, and only the champion names of teammates and enemies: no Riot IDs, no other player's items, and no win rates. Reroll does not send it anywhere. Augments seen but not confirmed are not listed as taken: an earlier offer with no confirmed card is given as "probably took one of these". The offer being chosen from is listed card by card with the rerolls seen on it. An offer that left the screen less than 60 seconds ago is described as possibly still open, because hiding the cards in game looks the same as picking one. While another window is in front of the game, an open offer is held as last read. The text also names the Mayhem build paths of the item build panel with their source, patch and pick rate, and the augments picked most on the champion that have not been offered yet, by rarity, from the augment source. Both are pick frequencies.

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
