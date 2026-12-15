import { execFileSync } from "node:child_process";

const repository = "https://github.com/diegoag64/exact3-vr.git";
const version = /^v(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/;
const git = (cwd,...args) => execFileSync("git",args,{cwd,encoding:"utf8",windowsHide:true}).trim();

export function sdkRevision(ref, remote=repository) {
  if (/^[0-9a-f]{40}$/.test(ref)) return ref;
  if (!version.test(ref)) throw Error("Expected a full SDK commit or a tag like v0.1.0");
  const tag="refs/tags/"+ref;
  const lines=git(undefined,"ls-remote","--exit-code",remote,tag,tag+"^{}");
  const refs=new Map(lines.split(/\r?\n/).map(line=>line.split(/\s+/).reverse()));
  const commit=refs.get(tag+"^{}") ?? refs.get(tag);
  if (!/^[0-9a-f]{40}$/.test(commit)) throw Error("Cannot resolve SDK tag "+ref);
  console.log("Resolved exact3-vr",ref,commit);
  return commit;
}

export function publishedRevision(root, remote=repository) {
  const revision=git(root,"rev-parse","HEAD");
  if (git(root,"branch","-r","--contains",revision,"--list","origin/*")) return revision;
  // A depth-one tag clone has no remote-tracking branch. Check the
  // published tag's peeled commit before writing any project files.
  const tags=git(root,"tag","--points-at",revision).split(/\r?\n/).filter(t=>version.test(t));
  if (tags.some(tag=>sdkRevision(tag,remote)===revision)) return revision;
  throw Error("Create a project from a published revision of exact3-vr");
}
