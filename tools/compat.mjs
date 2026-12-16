import { withTemporaryDirectory } from "./temporary.mjs";
import { upgradeSdk } from "./upgrade.mjs";
// Exercise a candidate engine in a private copy. Never change the caller's
// manifests, lockfiles or regular build products.
import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync } from "node:fs";
import { dirname, join, resolve } from "node:path";

process.chdir(resolve(import.meta.dir, ".."));
const engine = "https://github.com/expo/exact3.git";
const args = process.argv.slice(2);
const revision = args[0] ?? execFileSync("git", ["ls-remote", "--exit-code", engine, "refs/heads/main"],
  {encoding:"utf8", windowsHide:true}).split(/\s/)[0];
if (args.length > 1 || !/^[0-9a-f]{40}$/.test(revision))
  throw Error("Expected an optional full lowercase Exact3 commit SHA");
withTemporaryDirectory(resolve("target"), "compat-", dir => {
  console.log("Testing Exact3", revision, "in", dir);
  const files = execFileSync("git", ["ls-files","-z"], {encoding:"utf8", windowsHide:true});
  const paths = new Set(files.split("\0").filter(Boolean));
  paths.add("tools/temporary.mjs");
  for (const path of paths) {
    const dest = join(dir,path);
    mkdirSync(dirname(dest),{recursive:true});
    copyFileSync(path,dest);
  }
  const previous = process.cwd();
  process.chdir(dir);
  try {
    delete process.env.CARGO_TARGET_DIR;
    function run(cmd, ...args) {
      execFileSync(cmd,args,{stdio:"inherit",windowsHide:true});
    }
    upgradeSdk(revision);
    run(process.execPath,"tools/check.mjs");
    if (process.platform === "win32") {
      run(process.execPath,"tools/tracking.mjs","--offscreen");
      run(process.execPath,"tools/workshop.mjs","check");
      run(process.execPath,"tools/native.mjs");
      run(process.execPath,"tools/studio.mjs","check");
    }
    console.log("Local compatibility checks passed on", revision);
  } finally {
    process.chdir(previous);
  }
});
