import { expect, test } from "bun:test";
import { validateProject, qualifyProject } from "./project-api.mjs";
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
import { regressions } from "./limits.mjs";
test("project budgets distinguish framerate from frametime",()=>{
  const limits={ms:{absolute:1,relative:.2},fps:{absolute:2,lower:true}};
  expect(regressions({ms:10,fps:90},{ms:12,fps:88},limits)).toEqual([]);
  expect(regressions({ms:10,fps:90},{ms:13,fps:87},limits)).toEqual(["ms","fps"]);
  expect(()=>regressions({},{},limits)).toThrow("Missing ms");
});
