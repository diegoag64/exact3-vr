import { expect, test } from "bun:test";
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { withTemporaryDirectory } from "./temporary.mjs";

test("checks remove only their own workspace on success and failure", () => {
  const root = mkdtempSync(join(tmpdir(), "vr-test-"));
  try {
    const receipt = join(root, "passed.json");
    writeFileSync(receipt, "saved");
    const first = withTemporaryDirectory(root, "run-", dir => {
      writeFileSync(join(dir, "test.png"), "image");
      let second;
      expect(() => withTemporaryDirectory(root, "run-", other => {
        second = other;
        throw Error("failed check");
      }, false)).toThrow("failed check");
      expect(existsSync(second)).toBe(false);
      expect(existsSync(dir)).toBe(true);
      return dir;
    }, false);
    expect(existsSync(first)).toBe(false);
    expect(readFileSync(receipt, "utf8")).toBe("saved");
    const kept = withTemporaryDirectory(root, "run-", dir => dir, true);
    expect(existsSync(kept)).toBe(true);
  } finally {
    rmSync(root, {recursive:true});
  }
});
