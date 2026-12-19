import { publishedRevision } from "./revisions.mjs";
// Start a separate project at a published, immutable SDK revision.
import { copyFileSync, cpSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { workshopApp } from "./workshop-app.mjs";
import { execFileSync } from "node:child_process";
import { pins } from "./doctor.mjs";
const [folder,...extra]=process.argv.slice(2);
const native=extra.length===1 && extra[0]==="--native";
if (!folder || folder.startsWith("--") || (extra.length && !native)) throw Error("Provide a new project directory");
const target=resolve(folder);
const { name } = workshopApp(target);
const root=resolve(import.meta.dir,"..");
const revision=publishedRevision(root);
const engine=pins([join(root,"Cargo.toml")])["expo/exact"];
const sample=native?"studio":"workshop";
const starter=join(root,"examples",sample);
const manifest=readFileSync(join(starter,"Cargo.toml"),"utf8")
  .replace(`name = "vr-${sample}"`,'name = "vr-'+name+'"')
  .replace(/^([\w-]+)(?:\.workspace = true| = \{ path = .+)\r?$/gm,(_,pkg)=>{
    const external=["exact-game-xr","exact-vr-native","exact-vr-blocks","exact-vr-interaction","exact-game-quest-vulkan"].includes(pkg);
    const repository=external?"diegoag64/exact3-vr":"expo/exact";
    const features=pkg==="exact-game-quest-vulkan"?', features = ["simulator"]':"";
    return pkg+' = { git = "https://github.com/'+repository+'.git", rev = "'+(external?revision:engine)+'"'+features+' }';
  });
if (manifest.includes(".workspace") || manifest.includes("path =")) throw Error("Unexpected starter dependency");
mkdirSync(target); // Refuse existing directories, including other projects.
mkdirSync(join(target,"tools"));
cpSync(join(starter,"src"),join(target,"src"),{recursive:true});
if (native) {
  const lib=join(target,"src/lib.rs");
  const source=readFileSync(lib,"utf8").replace(/^#\[path = "\.\.\/\.\.\/workshop\/src\/audio\.rs"\]\r?\n/m,"");
  if (source.includes("../workshop")) throw Error("Unexpected shared audio path");
  writeFileSync(lib,source);
  copyFileSync(join(root,"examples/workshop/src/audio.rs"),join(target,"src/audio.rs"));
}
const config=readFileSync(join(starter,"vr.config.mjs"),"utf8")
  .replaceAll(`"vr-${sample}"`,JSON.stringify("vr-"+name))
  .replace(`"vr_${sample}"`,JSON.stringify("vr_"+name))
  .replace(JSON.stringify(native?"Studio":"Workshop"),JSON.stringify(name))
  .replace(`"dev.exact3vr.${sample}"`,JSON.stringify(workshopApp(target).id))
  .replace(`probe:"${sample}"`,"probe:"+JSON.stringify(workshopApp(target,true).consumer))
  .replace(`"examples/${sample}/play.xr"`,'"play.xr"')
  .replace(`"${sample}.vk"`,JSON.stringify(name+".vk"));
writeFileSync(join(target,"vr.config.mjs"),config);
const main=join(target,"src/main.rs");
writeFileSync(main,readFileSync(main,"utf8").replace(`vr_${sample}::`,"vr_"+name+"::"));
const simulator=join(target,"src/simulator.rs");
writeFileSync(simulator,readFileSync(simulator,"utf8")
  .replace(`"${sample}-v1"`,JSON.stringify("game-"+name+"-v1"))
  .replace(`"${sample}.vk"`,JSON.stringify(name+".vk"))
  .replace(`"${sample}.metal"`,JSON.stringify(name+".metal"))
  .replace(JSON.stringify(native?"Studio":"Workshop"),JSON.stringify(name)));
copyFileSync(join(starter,"play.xr"),join(target,"play.xr"));
for (const file of ["rust-toolchain.toml","LICENSE","Cargo.lock"]) copyFileSync(join(root,file),join(target,file));
copyFileSync(join(root,"tools/project.mjs"),join(target,"tools/vr.mjs"));
writeFileSync(join(target,"Cargo.toml"),manifest+'\n[workspace]\n\n[profile.dev]\nopt-level = 1\ndebug = "line-tables-only"\n');
writeFileSync(join(target,".gitignore"),"/target/\n.env\n*.xrt\n");
writeFileSync(join(target,"README.md"),"# "+name+"\n\nRun `bun tools/vr.mjs doctor desktop`, then `bun tools/vr.mjs check` or `bun tools/vr.mjs sim`. Edit vr.config.mjs, src/game.rs and play.xr together. Use bun tools/vr.mjs upgrade SDK_SHA to refresh both pins. Commit Cargo.lock.\n\n[Controls and safe Quest qualification](https://github.com/diegoag64/exact3-vr/tree/"+revision+"/examples/"+sample+")\n");
execFileSync("cargo",["tree","--depth","0"],{cwd:target,stdio:"inherit",windowsHide:true});
console.log("Created",target,"with Exact3 VR",revision);
