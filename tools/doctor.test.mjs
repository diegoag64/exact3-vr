import { test, expect } from "bun:test";
import { mkdirSync, mkdtempSync, writeFileSync, rmSync } from "node:fs";
import { join } from "node:path";
import { tmpdir } from "node:os";
import { pins, discover, androidPlatform } from "./doctor.mjs";
import { handoff, unworn } from "./vr.mjs";
import { workshopApp } from "./workshop-app.mjs";

test("a generated game cannot replace an SDK app or its probe", () => {
  expect(workshopApp().id).toBe("dev.exact3vr.workshop");
  expect(workshopApp(undefined, true).id).toBe("dev.exact3vr.script.consumer.workshop");
  for (const name of ["tracking", "workshop", "kitchen", "x".repeat(39)]) {
    const root = join("games", name);
    expect(workshopApp(root).id).toBe("dev.exact3vr.games." + name);
    expect(workshopApp(root, true)).toEqual({
      name, consumer: "game_" + name, id: "dev.exact3vr.script.consumer.game_" + name,
    });
  }
  expect(() => workshopApp("Invalid-Name")).toThrow("lowercase");
});

test("check all Exact3 revisions across consumer and host manifests",()=>{
  const root = mkdtempSync(join(tmpdir(),"vr-doctor-"));
  const a=join(root,"a"), b=join(root,"b");
  const dep=sha=>'core = { git = "https://github.com/expo/exact.git", rev = "'+sha+'" }';
  try {
    for (const version of ["34","37.2","preview"]) mkdirSync(join(root,"platforms","android-"+version),{recursive:true});
    expect(androidPlatform(root)).toBe(join(root,"platforms","android-37.2"));
    writeFileSync(a,dep("a".repeat(40)));
    writeFileSync(b,dep("a".repeat(40)));
    expect(pins([a,b])["expo/exact"]).toBe("a".repeat(40));
    for (const bad of ["b".repeat(40),"main"]) {
      writeFileSync(b,dep(bad));
      expect(()=>pins([a,b])).toThrow("revision");
    }
    expect(discover({ANDROID_SDK_ROOT:root,ANDROID_NDK_HOME:b}).ANDROID_NDK_HOME).toBe(b);
  } finally {rmSync(root,{recursive:true,force:true});}
});

test("find the Android Studio SDK and its newest NDK on a Mac",()=>{
  const home = mkdtempSync(join(tmpdir(),"vr-mac-"));
  try {
    const sdk = join(home,"Library/Android/sdk");
    for (const ndk of ["27.2.12479018","28.2.13676358"]) mkdirSync(join(sdk,"ndk",ndk),{recursive:true});
    const found = discover({},"darwin",home);
    expect(found.ANDROID_HOME).toBe(sdk);
    expect(found.ANDROID_NDK_HOME).toBe(join(sdk,"ndk","28.2.13676358"));
    const explicit = join(home,"explicit");
    expect(discover({ANDROID_HOME:explicit},"darwin",home).ANDROID_HOME).toBe(explicit);
    expect(discover({},"linux",home).ANDROID_HOME).toBeUndefined();
  } finally {rmSync(home,{recursive:true,force:true});}
});

test("only accept exact handoff and automation arguments",()=>{
  const {accept}=handoff("handoff.mjs");
  expect(accept(["123","check"])).toBe(true);
  expect(accept(["123","restore","empty"])).toBe(true);
  expect(accept(["123","restore","1"])).toBe(false);
  expect(unworn(["--unworn"])).toBe(true);
  expect(unworn(["--unworn","--run"])).toBe(false);
});
