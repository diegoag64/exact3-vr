import { mkdirSync, mkdtempSync, rmSync } from "node:fs";
import { join } from "node:path";

// Only the fresh child belongs to this synchronous check. Its parent may
// contain user recordings, qualification receipts and other concurrent runs.
export function withTemporaryDirectory(parent, prefix, check, keep = process.env.EXACT_VR_KEEP_TEMP === "1") {
  mkdirSync(parent, {recursive:true});
  const dir = mkdtempSync(join(parent, prefix));
  try {
    return check(dir);
  } finally {
    if (keep) console.log("Retained VR check files", dir);
    else rmSync(dir, {recursive:true, maxRetries:5, retryDelay:200});
  }
}
