// The scripted probe moves its cameras independently of the wearer.
import { execFileSync, spawnSync, spawn } from "node:child_process";
import { join } from "node:path";
import { closeSync, openSync, mkdirSync, readFileSync, unlinkSync, writeFileSync } from "node:fs";
import { checkHandoff, restoreHandoff } from "./quest-handoff.mjs";

import { createHash } from "node:crypto";
import { consumerId } from "../android/build.mjs";

const pause = "debug.oculus.guardian_pause";
const failure = /FATAL EXCEPTION|panicked|tracking failed|Vulkan validation: ERROR|Validation Error|VUID-/;

export function report(log) {
  if (failure.test(log)) throw Error("Scripted probe or Vulkan validation failed");
  const done = log.match(/XR_SCRIPTED complete pairs=(\d+) focused=1440 mode=(\w+)/);
  const checks = [...log.matchAll(/XR_CHECK n=(\d+) hash=(\d+)/g)];
  if (!log.includes("Vulkan stereo projection submitted") ||
      log.includes("Vulkan direct projection submitted") ||
      !done || Number(done[1]) < 1440 || done[2] !== "TwoPass" ||
      log.includes("Tracking output direct") ||
      !log.includes("Vulkan live validation complete") ||
      checks.length !== 8 || checks.some((m, i) => Number(m[1]) !== 180 * (i + 1)))
    throw Error("Missing checkpoints, validation or expected stereo mode");
  return { mode: done[2], pairs: Number(done[1]), focused: 1440,
    hashes: checks.map(m => m[2]), validation: "passed" };
}

export function withHandoff(shell, journal, run, sleep = Bun.sleepSync) {
  const original = checkHandoff(shell);
  journal.save(original || "empty");
  try {
    shell("am", "broadcast", "-a", "com.oculus.vrpowermanager.prox_close");
    if (!shell("dumpsys", "power").includes("mWakefulness=Awake"))
      shell("input", "keyevent", "KEYCODE_WAKEUP");
    shell("setprop", pause, "1");
    if (shell("getprop", pause) !== "1") throw Error("Guardian pause failed");
    sleep(2500);
    return run();
  } finally {
    restoreHandoff(shell, original);
    checkHandoff(shell, original);
    journal.clear();
  }
}

// Android may return from am start before the new process is visible.
export function probePid(shell, id) {
  try {
    const pid = shell("pidof", id);
    if (!/^\d+$/.test(pid)) throw Error("Expected one probe process");
    return pid;
  } catch (error) {
    if (error.status === 1 && !error.stderr?.trim() && !error.stdout?.trim()) return;
    throw error;
  }
}

// A consumer can extend the run for a soak or request one sleep/wake
// after an application marker. Neither option accepts arbitrary ADB commands.
export function qualifyConsumer({ target, probe, complete, report, timeoutMs = 55000, sleepAfter }) {
  if (!Number.isInteger(timeoutMs) || timeoutMs < 1000 || timeoutMs > 720000)
    throw Error("Expected a bounded session of at most 12 minutes");
  if (sleepAfter !== undefined && (typeof sleepAfter !== "string" || !sleepAfter))
    throw Error("Invalid sleep marker");
  const id = consumerId(probe.name);
  if (!complete || typeof complete !== "string" || typeof report !== "function")
    throw Error("Provide a completion marker and report function");
  const digest = createHash("sha256").update(readFileSync(probe.apk)).digest("hex");
  if (digest !== probe.sha256) throw Error("Scripted APK changed since packaging");
  return session({ android: true, target, apk: probe.apk }, { id, complete, report, timeoutMs, sleepAfter });
}

export function qualifyDesktop({ target, executable, complete, report }) {
  if (!complete || typeof complete !== "string" || typeof report !== "function")
    throw Error("Provide a completion marker and report function");
  return session({ android: false, target, executable }, { complete, report });
}

export function sleepWake(shell, sleep = Bun.sleepSync) {
  try {
    shell("input", "keyevent", "KEYCODE_SLEEP");
    sleep(2500);
    if (!/mWakefulness=(Asleep|Dozing)/.test(shell("dumpsys", "power")))
      throw Error("Headset did not suspend");
  } finally {
    shell("input", "keyevent", "KEYCODE_WAKEUP");
  }
}

export function qualify(options) {
  return session(options);
}

function session({ android, target, executable, apk }, consumer) {
  const serial = process.env.ANDROID_SERIAL;
  if (!serial || !/^[\w.:-]+$/.test(serial)) throw Error("Set ANDROID_SERIAL for one Quest 3");
  const adb = join(process.env.ANDROID_HOME, "platform-tools", process.platform === "win32" ? "adb.exe" : "adb");
  const call = (args, timeout = 10000) => execFileSync(adb, ["-s", serial, ...args],
    { encoding: "utf8", timeout, windowsHide: true, maxBuffer: 8 << 20 }).trim();
  const shell = (...args) => call(["shell", ...args]);
  if (shell("getprop", "ro.product.model") !== "Quest 3") throw Error("Expected Quest 3");
  const activity = () => shell("dumpsys", "activity", "activities").split("\n")
    .find(line => /(?:topResumedActivity|mResumedActivity|ResumedActivity)[:=]/.test(line)) ?? "";
  function ready() {
    const top = activity();
    const expected = android ? / com\.oculus\.(vrshell|shellenv|launcher)\// : / VirtualDesktop\.Android\//;
    if (!expected.test(top) || top.includes("DialogActivity"))
      throw Error(android ? "Return to Quest Home" : "Connect Virtual Desktop first");
  }
  const dir = join(target, "qualification");
  mkdirSync(dir, { recursive: true });
  const pending = join(dir, "restore.txt");
  const journal = {
    save: value => writeFileSync(pending, serial + " restore " + value + "\n", { flag: "wx" }),
    clear: () => unlinkSync(pending),
  };
  const name = "two-pass";
  const id = consumer?.id ?? "dev.exact3vr.script.tracking";
  const output = join(dir, (android ? "quest-" : "windows-") + name + "-" + Date.now());
  const record = log => {
    writeFileSync(output + ".log", log);
    if (failure.test(log)) throw Error("Probe failed. See " + output + ".log");
  };
  function standalone() {
    let stream;
    let slept = false;
    try {
      shell("am", "start", "-S", "-n", id + "/dev.exact.quest.QuestActivity");
      const until = performance.now() + (consumer?.timeoutMs ?? 55000);
      let pid;
      while (performance.now() < until) {
        Bun.sleepSync(800);
        pid ||= probePid(shell, id);
        if (!pid) continue;
        const tags = ["exact-xr:I", "AndroidRuntime:E", "Validation:E", "vulkan:W"];
        let log;
        if (consumer?.timeoutMs > 55000) {
          // The Android log ring can wrap many times during a long run.
          const file = output + ".metrics";
          if (!stream) {
            const fd = openSync(file, "wx");
            try {
              stream = spawn(adb, ["-s", serial, "logcat", "--pid=" + pid, "-v", "epoch",
                "-T", "10000", "-s", ...tags, "VrApi:I"],
                {stdio:["ignore",fd,"inherit"], windowsHide:true});
            } finally { closeSync(fd); }
          }
          log = readFileSync(file, "utf8");
          if (probePid(shell, id) !== pid && !log.includes(consumer.complete))
            throw Error("Long-running probe stopped unexpectedly");
        } else {
          log = call(["logcat", "-d", "--pid=" + pid, "-v", "raw", "-s", ...tags]);
        }
        if (!stream || failure.test(log) || log.includes(consumer.complete)) record(log);
        if (consumer?.sleepAfter && !slept && log.includes(consumer.sleepAfter)) {
          if (!activity().includes(" " + id + "/")) throw Error("Probe lost foreground before sleep");
          sleepWake(shell);
          slept = true;
        }
        if (consumer) {
          if (log.includes(consumer.complete)) {
            if (consumer.sleepAfter && !slept) throw Error("Missing sleep marker");
            return consumer.report(log);
          }
        } else if (log.includes("Standalone Vulkan tracking complete")) return report(log);
      }
      throw Error("Scripted session timed out");
    } finally {
      try { stream?.kill(); } finally { shell("am", "force-stop", id); }
    }
  }
  function desktop() {
    const args = ["--tracking", "--unworn"];
    const result = spawnSync(executable, args, { encoding: "utf8", timeout: 60000,
      windowsHide: true, env: { ...process.env, EXACT_XR_VALIDATE: "1" } });
    const log = (result.stdout || "") + (result.stderr || "");
    record(log);
    if (result.status !== 0) throw result.error || Error("Desktop probe failed. See " + output + ".log");
    if (consumer) {
      if (!log.includes(consumer.complete)) throw Error("Incomplete desktop session");
      return consumer.report(log);
    }
    return report(log);
  }
  checkHandoff(shell);
  ready();
  let installed = false;
  try {
    if (android) {
      if (shell("pm", "list", "packages", id).split("\n").includes("package:" + id))
        throw Error("Remove the previous isolated probe before testing");
      if (!call(["install", apk], 90000).includes("Success")) throw Error("Probe install failed");
      installed = true;
    }
    ready();
    const result = withHandoff(shell, journal, () => {
      if (android && activity().includes("LaunchCheckRequires6dofDialogActivity")) {
        shell("input", "keyevent", "KEYCODE_BACK");
        Bun.sleepSync(1000);
      }
      ready();
      return android ? standalone() : desktop();
    });
    writeFileSync(output + ".json", JSON.stringify(result, null, 2) + "\n");
    console.log(output + ".json", result);
    return result;
  } finally {
    if (installed && !call(["uninstall", id], 30000).includes("Success"))
      throw Error("Check temporary package " + id);
  }
}
