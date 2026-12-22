// Adds the portable zip to the update feed, for the release workflow:
// `node scripts/add-portable-update.mjs latest.json <zip>.sig <download url>`.
//
// The target's name must match `UPDATE_TARGET` in apps/desktop/src-tauri/src/portable.rs.
import { readFileSync, writeFileSync } from "node:fs";

const [feedPath, signaturePath, url] = process.argv.slice(2);
if (!url) {
  console.error("usage: node scripts/add-portable-update.mjs <latest.json> <signature file> <url>");
  process.exit(1);
}
const feed = JSON.parse(readFileSync(feedPath, "utf8"));
const signature = readFileSync(signaturePath, "utf8").trim();
if (!feed.platforms || !signature) {
  console.error("the feed has no platforms, or the signature is empty");
  process.exit(1);
}
feed.platforms["windows-x86_64-portable"] = { signature, url };
writeFileSync(feedPath, `${JSON.stringify(feed, null, 2)}\n`);
