// Keep Cargo's transitive resolution intact. Restore the original bytes if
// either graph fails to resolve, including after a partial lockfile write.
import { execFileSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import { resolve, dirname } from "node:path";
import { pins } from "./doctor.mjs";

const engine = "expo/exact3";
const host = "diegoag64/exact3-vr";
export const sha = value => typeof value === "string" && /^[0-9a-f]{40}$/.test(value);
export function repin(text, repo, revision) {
  if (!sha(revision)) throw Error("Expected a full lowercase Git commit");
  return text.split("\n").map(line => {
    if (line.trimStart().startsWith("#") || !line.includes("https://github.com/"+repo+".git")) return line;
    if (!/rev\s*=\s*"[a-f0-9]{40}"/.test(line)) throw Error("Unpinned dependency in "+line);
    return line.replace(/rev\s*=\s*"[a-f0-9]{40}"/, 'rev = "'+revision+'"');
  }).join("\n");
}
function cargo(manifest, locked=false) {
  return JSON.parse(execFileSync("cargo",["metadata","--manifest-path",manifest,
    "--format-version","1","--filter-platform","x86_64-pc-windows-msvc",...(locked?["--locked"]:[])],
    {encoding:"utf8",windowsHide:true,maxBuffer:64<<20})).packages;
}

export function upgrade(revision, manifests, roots, resolveGraph=cargo) {
  if (!sha(revision)) throw Error("Expected one full lowercase Git commit");
  const old=pins(manifests);
  const consumer=Boolean(old[host]);
  const originals=new Map([...manifests,...roots.map(m=>resolve(dirname(m),"Cargo.lock"))]
    .map(path=>[path,readFileSync(path)]));
  const update=(repo,rev)=>{
    for (const path of manifests) {
      const before=readFileSync(path,"utf8");
      const after=repin(before,repo,rev);
      if (before!==after) writeFileSync(path,after);
    }
    if (pins(manifests)[repo]!==rev) throw Error("Could not update "+repo);
  };
  try {
    let exact=revision;
    if (consumer) {
      update(host,revision);
      const hosts=resolveGraph(roots[0]).filter(p=>p.name==="exact-game-quest-vulkan");
      if (hosts.length!==1 || hosts[0].source!=="git+https://github.com/"+host+".git?rev="+revision+"#"+revision)
        throw Error("Unexpected SDK source");
      exact=pins([resolve(dirname(hosts[0].manifest_path),"../../Cargo.toml")])[engine];
    }
    update(engine,exact);
    for (const root of roots) {
      resolveGraph(root);
      const packages=resolveGraph(root,true);
      for (const {source} of packages) {
        for (const [repo,rev] of [[engine,exact],[host,revision]]) {
          if (source?.startsWith("git+https://github.com/"+repo+".git?") && !source.endsWith("#"+rev))
            throw Error("Mixed Cargo sources for "+repo);
        }
      }
    }
    console.log("Updated VR pins",pins(manifests));
  } catch (error) {
    for (const [path,bytes] of originals) writeFileSync(path,bytes);
    throw error;
  }
}

export function upgradeSdk(revision) {
  const files=["Cargo.toml","examples/hello-vr/Cargo.toml"];
  upgrade(revision,files,files);
}
if (import.meta.main) {
  if (process.argv.length!==3) throw Error("Expected one Exact3 commit");
  upgradeSdk(process.argv[2]);
}
