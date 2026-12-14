// Stage only the Khronos loader. The user's active runtime supplies the headset.
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { dirname, join, resolve } from "node:path";

export async function stagePcVr(executable) {
  if (process.platform !== "win32" || process.arch !== "x64")
    throw Error("The PC VR host targets x64 Windows.");
  if (!existsSync(executable))
    throw Error("Build the Windows executable first.");
  const version = "1.1.63";
  const file = "openxr_loader_windows-" + version + ".zip";
  const cache = join(
    process.env.XDG_CACHE_HOME ?? join(homedir(), ".cache"),
    "exact/openxr-loader",
    version,
  );
  const archive = join(cache, file);
  let bytes;
  if (existsSync(archive)) bytes = readFileSync(archive);
  else {
    const response = await fetch(
      "https://github.com/KhronosGroup/OpenXR-SDK-Source/releases/download/release-" +
        version +
        "/" +
        file,
    );
    if (!response.ok)
      throw Error("OpenXR loader download failed (" + response.status + ")");
    bytes = new Uint8Array(await response.arrayBuffer());
  }
  if (
    createHash("sha256").update(bytes).digest("hex") !==
    "01c631aeabbfe0879540f77ef833416c532a20746285b494630160c23588b771"
  )
    throw Error("Unexpected OpenXR loader checksum. Check " + archive);
  if (!existsSync(archive)) {
    mkdirSync(cache, { recursive: true });
    writeFileSync(archive, bytes);
  }
  const result = Bun.spawnSync([
    "tar.exe",
    "-xOf",
    archive,
    "x64/bin/openxr_loader.dll",
  ]);
  if (result.exitCode !== 0 || result.stdout.toString("ascii", 0, 2) !== "MZ")
    throw Error("Failed to extract x64 OpenXR loader");
  writeFileSync(
    join(dirname(resolve(executable)), "openxr_loader.dll"),
    result.stdout,
  );
}
