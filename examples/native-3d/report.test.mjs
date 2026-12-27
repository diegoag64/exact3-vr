import {test,expect} from "bun:test";
import {report} from "./vr.config.mjs";

const validation="Vulkan live validation enabled\nVulkan live validation complete\n";
const sample="VrApi: FPS=90/90 App=3.5ms Tear=0 Stale=1\n";
const session="Vulkan stereo projection submitted\nVulkan projection frames=1080 period_ns=11111219 cpu_over=0 host_max_us=100 focused=true\nNATIVE_STEADY eyes=fixture\n"+
  sample.repeat(9)+"NATIVE_OK focused=1080 build_p50_us=50 build_p95_us=70\nNative closed";
test("the counter benchmark needs the panel transition and the original benchmark excludes it",()=>{
  const counter=session.replace("NATIVE_OK","NATIVE_COUNTER verified_samples=2 ticket=done\nNATIVE_OK");
  expect(report(counter,{bench:true,counter:true}).workload).toBe("counter-2x");
  expect(()=>report(counter,{bench:true,counter:true,samples:"1"})).toThrow();
  expect(()=>report(counter.replace("verified_samples","samples"),{bench:true,counter:true})).toThrow();
  const slow=counter.replaceAll("samples=2","samples=1").replaceAll("FPS=90/90","FPS=65/90");
  expect(report(slow,{bench:true,counter:true,samples:"1"}).meetsFpsTarget).toBe(false);
  expect(()=>report(session,{bench:true,counter:true})).toThrow();
  expect(()=>report(counter,{bench:true})).toThrow();
});
test("validation and timing sessions are distinct",()=>{
  expect(report(validation+session).focused).toBe(1080);
  for (const log of [session,validation+session+" VUID-test",validation+session.replace("1080","300")])
    expect(()=>report(log)).toThrow();
  expect(()=>report(validation+session,{bench:true})).toThrow();
});
test("only complete, steady 90 Hz samples count",()=>{
  const result=report(sample+session+sample,{bench:true});
  expect(result.stale).toBe(8);
  const high=session.replaceAll("90/90","120/120").replace("11111219","8333333");
  expect(report(high,{bench:true,expectedHz:120}).minimumFps).toBe(120);
  expect(()=>report(high,{bench:true})).toThrow();
  expect(()=>report(validation+high,{expectedHz:90})).toThrow();
  expect(report(validation+high).predictedPairsByHz).toEqual({120:1080});
  expect(result.appMedianMs).toBe(3.5);
  for (const changed of [session.replaceAll("/90","/72"),session.replaceAll("Tear","Miss"),session.replaceAll(sample,"")])
    expect(()=>report(changed,{bench:true})).toThrow();
});
test("soak needs ten steady minutes and continuous samples",()=>{
  const long=session.replaceAll("1080","54180").replace(sample.repeat(9),sample.repeat(601))
    .replace("NATIVE_OK","NATIVE_SOAK steady_ms=600002\nNATIVE_OK");
  const mode={soak:true,bench:true};
  expect(report(long,mode).samples).toBe(600);
  const cycle="session VISIBLE\nsession FOCUSED\n";
  expect(()=>report(long.replace(sample,sample+cycle),mode)).toThrow("Interrupted");
  expect(report(cycle+long.replace("NATIVE_OK","session VISIBLE\nNATIVE_OK"),mode).samples).toBe(600);
  for(const bad of [long.replace("600002","599999"),long.replace(sample.repeat(100),""),session])
    expect(()=>report(bad,mode)).toThrow();
  expect(()=>report(long,{bench:true})).toThrow();
});
test("GPU reports require both eyes and account for every steady pair per pass",()=>{
  function profile(names) {
    return ["left","right"].flatMap(eye=>names.map((name,i)=>
      `exact-xr: NATIVE_GPU eye=${eye} pass=${i} name=${name} samples=897 unavailable=2 missing=1 p50_ns=300 p95_ns=450\n`)).join("");
  }
  const room=profile(["post.scene","post_fragment_6"]);
  const log=session.replace("NATIVE_OK",room+"NATIVE_OK");
  const options={bench:true,gpuTimings:true};
  expect(report(log,options).gpuPasses.right[1]).toEqual({
    name:"post_fragment_6",samples:897,unavailable:2,missing:1,medianNs:300,p95Ns:450
  });
  const counter=log.replace(room,profile(["sun.0","post.scene","post_fragment_6"])+
    "NATIVE_COUNTER verified_samples=2 ticket=done\n");
  expect(report(counter,{...options,counter:true}).gpuPasses.left[0].name).toBe("sun.0");
  expect(()=>report(log,{bench:true})).toThrow();
  for (const bad of [session,log+room,log.replace("right","left"),log.replace("897","896"),
    log.replace("450","200"),log.replace("post.scene","sun.0"),log.replace("897","0")])
    expect(()=>report(bad,options)).toThrow();
});
