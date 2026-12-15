import {test,expect} from "bun:test";
import {report} from "./vr.config.mjs";

const validation="Vulkan live validation enabled\nVulkan live validation complete\n";
const sample="VrApi: FPS=90/90 App=3.5ms Tear=0 Stale=1\n";
const session="Vulkan stereo projection submitted\nNATIVE_STEADY eyes=fixture\n"+
  sample.repeat(9)+"NATIVE_OK focused=1080 build_p50_us=50 build_p95_us=70\nNative closed";
test("validation and timing sessions are distinct",()=>{
  expect(report(validation+session).focused).toBe(1080);
  for (const log of [session,validation+session+" VUID-test",validation+session.replace("1080","300")])
    expect(()=>report(log)).toThrow();
  expect(()=>report(validation+session,{bench:true})).toThrow();
});
test("only complete, steady 90 Hz samples count",()=>{
  const result=report(sample+session+sample,{bench:true});
  expect(result.stale).toBe(8);
  expect(result.appMedianMs).toBe(3.5);
  for (const changed of [session.replaceAll("/90","/72"),session.replaceAll("Tear","Miss"),session.replaceAll(sample,"")])
    expect(()=>report(changed,{bench:true})).toThrow();
});
