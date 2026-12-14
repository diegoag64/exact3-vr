import { basename } from "node:path";
import { consumerId } from "../android/build.mjs";

// The bundled app keeps its original ID. Generated games and their probes
// must stay distinct from SDK examples even when the directory is renamed.
export function workshopApp(project, scripted = false) {
  const name = project === undefined ? "workshop" : basename(project);
  if (!/^[a-z][a-z0-9_]{0,38}$/.test(name))
    throw Error("Choose a lowercase project name with letters, numbers or underscores");
  const suffix = project === undefined ? name : "games." + name;
  if (!scripted) return { name, id: "dev.exact3vr." + suffix };
  const consumer = project === undefined ? name : "game_" + name;
  return { name, id: consumerId(consumer), consumer };
}
