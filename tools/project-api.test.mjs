import { expect, test } from "bun:test";
import studio from "../examples/studio/vr.config.mjs";
import { validateProject, qualifyProject, projectReport } from "./project-api.mjs";
import { readFileSync } from "node:fs";
import { withPermissions } from "../android/build.mjs";
import workshop from "../examples/workshop/vr.config.mjs";
test("separate games own their qualification and replay cases",()=>{
  const app={...workshop,package:"demo",bin:"demo",library:"demo",id:"org.example.demo",probe:"demo",
    scenarios:[{name:"turn",script:"turn.xr"}],
    qualification:{complete:"Finished",report:log=>log==="Finished"}};
  expect(validateProject(app).qualification.report("Finished")).toBe(true);
  expect(()=>workshop.qualification.report("Finished")).toThrow();
  expect(()=>validateProject({...app,id:"dev.exact3vr.script.consumer.demo"})).toThrow();
  expect(()=>validateProject({...app,scenarios:app.scenarios.concat(app.scenarios)})).toThrow();
  expect(()=>qualifyProject(app,".",{name:"workshop"})).toThrow("another project");
});

test("Studio reports runtime cadence and checks every focused pair when targeted",()=>{
  const log=[
    "Vulkan stereo projection submitted", "Vulkan live validation complete",
    "STUDIO_OK pairs=270 actions=3 audio=nonzero build_p95_us=200",
    "Vulkan projection frames=1 period_ns=11111216 focused=true",
    "Vulkan projection frames=269 period_ns=13888888 focused=true",
  ].join("\n");
  const previous=process.env.EXACT_XR_TEST_HZ;
  try {
    delete process.env.EXACT_XR_TEST_HZ;
    const auto=projectReport(studio.qualification);
    expect(auto(log).predictedPairsByHz).toEqual({72:269,90:1});
    expect(()=>auto(log.replace("frames=269","frames=268"))).toThrow("270 timed");
    process.env.EXACT_XR_TEST_HZ="90";
    const targeted=projectReport(studio.qualification);
    expect(()=>targeted(log)).toThrow("Requested 90 Hz");
    expect(targeted(log.replace("13888888","11111111")).expectedHz).toBe(90);
  } finally {
    if (previous===undefined) delete process.env.EXACT_XR_TEST_HZ;
    else process.env.EXACT_XR_TEST_HZ=previous;
  }
});
import { regressions } from "./limits.mjs";
test("project budgets distinguish framerate from frametime",()=>{
  const limits={ms:{absolute:1,relative:.2},fps:{absolute:2,lower:true}};
  expect(regressions({ms:10,fps:90},{ms:12,fps:88},limits)).toEqual([]);
  expect(regressions({ms:10,fps:90},{ms:13,fps:87},limits)).toEqual(["ms","fps"]);
  expect(()=>regressions({},{},limits)).toThrow("Missing ms");
});

test("a game's Android permissions join the standard ones",()=>{
  const plain=readFileSync(new URL("../android/AndroidManifest.xml",import.meta.url),"utf8");
  const internet='<uses-permission android:name="android.permission.INTERNET"/>';
  expect(withPermissions(plain)).toBe(plain);
  const asked=withPermissions(plain,["android.permission.INTERNET"]);
  expect(asked.split(internet)).toHaveLength(2);
  expect(asked.replace("    "+internet+"\n","")).toBe(plain);
  for (const permissions of ["android.permission.INTERNET",['x"/><evil'],[1]])
    expect(()=>validateProject({...workshop,permissions})).toThrow("permission");
});
