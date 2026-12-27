import { test, expect } from "bun:test";
import { execFileSync } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { publishedRevision, sdkRevision } from "./revisions.mjs";

test("tag-only clones resolve published commits, including annotated tags",()=>{
  const dir=mkdtempSync(join(tmpdir(),"sdk-release-"));
  const source=join(dir,"origin"),clone=join(dir,"checkout");
  const git=(...args)=>execFileSync("git",["-c","user.name=Fixture","-c","user.email=test@example.org",
    "-c","commit.gpgsign=false","-c","tag.gpgsign=false",...args],{cwd:dir,encoding:"utf8",windowsHide:true}).trim();
  try {
    git("init","-q",source);
    git("-C",source,"commit","--allow-empty","-qm","initial");
    const sha=git("-C",source,"rev-parse","HEAD");
    git("-C",source,"tag","-a","v0.1.0","-m","test");
    git("-c","advice.detachedHead=false","clone","--quiet","--no-local","--depth","1","-b","v0.1.0",source,clone);
    expect(git("-C",clone,"branch","-r")).toBe("");
    expect(publishedRevision(clone,source)).toBe(sha);
    git("-C",source,"tag","v0.1.1");
    expect(sdkRevision("v0.1.1",source)).toBe(sha);
    expect(sdkRevision(sha,source)).toBe(sha);
    expect(()=>sdkRevision("main",source)).toThrow();
    git("-C",source,"commit","--allow-empty","-qm","different");
    git("-C",source,"tag","-f","v0.1.0");
    expect(()=>publishedRevision(clone,source)).toThrow("published revision");
  } finally { rmSync(dir,{recursive:true,force:true}); }
}, 30_000); // Launching the Git processes can take over five seconds on Windows.
