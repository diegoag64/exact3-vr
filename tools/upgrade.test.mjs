import { test, expect } from "bun:test";
import { mkdtempSync, writeFileSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { repin, upgrade } from "./upgrade.mjs";

const line='a = { git = "https://github.com/expo/exact3.git", rev = "'+"a".repeat(40)+'" }\r\n';
test("only replaces the requested repository and preserves comments and CRLF",()=>{
  expect(repin("# "+line+line,"expo/exact3","b".repeat(40))).toBe("# "+line+line.replace("a".repeat(40),"b".repeat(40)));
  expect(()=>repin(line,"expo/exact3","main")).toThrow();
});
test("failed locked verification restores manifests and lockfiles byte for byte",()=>{
  const dir=mkdtempSync(join(tmpdir(),"upgrade-"));
  try {
    const manifest=join(dir,"Cargo.toml"),lock=join(dir,"Cargo.lock");
    writeFileSync(manifest,line);
    writeFileSync(lock,"before\r\n");
    expect(()=>upgrade("b".repeat(40),[manifest],[manifest],(_,locked)=>{
      writeFileSync(lock,"changed");
      if (locked) throw Error("locked");
      return [];
    })).toThrow("locked");
    expect(readFileSync(manifest,"utf8")).toBe(line);
    expect(readFileSync(lock,"utf8")).toBe("before\r\n");
  } finally { rmSync(dir,{recursive:true,force:true}); }
});
