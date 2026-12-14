// Exercise a candidate engine in a private copy. Never change the caller's
// manifests, lockfiles or regular build products.
import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";

process.chdir(resolve(import.meta.dir, ".."));
const engine = "https://github.com/expo/exact3.git";
const args = process.argv.slice(2);
const revision = args[0] ?? execFileSync("git", ["ls-remote", "--exit-code", engine, "refs/heads/main"],
  {encoding:"utf8", windowsHide:true}).split(/\s/)[0];
if (args.length > 1 || !/^[0-9a-f]{40}$/.test(revision))
  throw Error("Expected an optional full lowercase Exact3 commit SHA");
mkdirSync("target", {recursive:true});
const dir = mkdtempSync(resolve("target/compat-"));
console.log("Testing Exact3", revision, "in", dir);
const files = execFileSync("git", ["ls-files","-z"], {encoding:"utf8", windowsHide:true});
for (const path of files.split("\0").filter(Boolean)) {
  const dest = join(dir,path);
  mkdirSync(dirname(dest),{recursive:true});
  copyFileSync(path,dest);
}
process.chdir(dir);
delete process.env.CARGO_TARGET_DIR;
function run(cmd, ...args) {
  execFileSync(cmd,args,{stdio:"inherit",windowsHide:true});
}
for (const path of ["Cargo.toml","examples/hello-vr/Cargo.toml"]) {
  const src = readFileSync(path,"utf8");
  if (!src.includes(engine)) throw Error("Missing upstream dependency in " + path);
  const next = src.split("\n").map(line => {
    if (!line.includes(engine)) return line;
    if (!/rev = "[a-f0-9]{40}"/.test(line)) throw Error("Unpinned dependency in " + path);
    return line.replace(/rev = "[a-f0-9]{40}"/, 'rev = "' + revision + '"');
  }).join("\n");
  writeFileSync(path,next);
  // Let Cargo update only what the new sources require.
  run("cargo","tree","--manifest-path",path,"--depth","0");
}
run(process.execPath,"tools/check.mjs");
if (process.platform === "win32") {
  run(process.execPath,"tools/tracking.mjs","--offscreen");
  run(process.execPath,"tools/workshop.mjs","check");
}
console.log("Local compatibility checks passed on", revision);
