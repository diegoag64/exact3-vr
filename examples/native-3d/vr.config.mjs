import {rates} from "../../tools/rates.mjs";
export default {
  package:"vr-native-3d", bin:"vr-native-3d", library:"vr_native_3d",
  title:"Native Stereo", id:"dev.exact3vr.native3d", probe:"native3d",
  shader:{fromSdk:true,package:"exact-vr-native",example:"bake_native",bundle:"native.vk"},
  qualification:{complete:"Native closed",report},
};

export function report(log,{bench=false,soak=false,counter=false,gpuTimings=false,samples="2",expectedHz=bench?90:null}={}) {
  const result=log.match(/NATIVE_OK focused=(\d+) build_p50_us=(\d+) build_p95_us=(\d+)/);
  const steady=log.match(/NATIVE_STEADY .*/);
  if (!result || !steady || !log.includes("Native closed") ||
      !log.includes("Vulkan stereo projection submitted") ||
      /panicked|Native failed|VUID-|Validation Error|FATAL EXCEPTION|validation: ERROR/.test(log) ||
      log.includes("Vulkan live validation complete")===bench ||
      log.includes("Vulkan live validation enabled")===bench)
    throw Error("Incomplete native stereo check or unexpected validation mode");
  if (counter!==log.includes(`NATIVE_COUNTER verified_samples=${samples} ticket=done`) || (!counter && log.includes("NATIVE_COUNTER")))
    throw Error("Unexpected native scene or unfinished panel");
  const focused=+result[1];
  const steadyMs=Number(log.match(/NATIVE_SOAK steady_ms=(\d+)/)?.[1]??0);
  if (soak ? !bench || steadyMs<600000 || focused<=180 : focused!==1080 || steadyMs)
    throw Error("Unexpected native workload length");
  const summary={workload:counter?`counter-${samples}x`:'room-1x',...rates(log,focused,expectedHz),geometry:steady[0],focused,steadyMs,buildMedianUs:+result[2],buildP95Us:+result[3]};
  if (gpuTimings) summary.gpuPasses=gpuPasses(log,counter,focused-180);
  else if (log.includes("NATIVE_GPU ")) throw Error("Unexpected GPU timing mode");
  // The runtime also records transitions that happen between submissions.
  // Ignore startup and the normal exit after the final timed frame.
  if (soak && /\bsession (?:VISIBLE|SYNCHRONIZED|STOPPING|IDLE)\b/.test(log.slice(steady.index,log.indexOf("NATIVE_SOAK"))))
    throw Error("Interrupted native soak");
  if (!bench) return {...summary,validation:"passed"};
  // qualifyConsumer captures only this APK's pid. Skip the first partial row.
  const rows=log.slice(steady.index,result.index).split("\n")
    .filter(row=>/VrApi\s*:.*App=/.test(row)).slice(1);
  if (rows.length<(soak?540:Math.max(3,Math.floor(630/expectedHz)))) throw Error("Insufficient steady VrApi measurements");
  const metric=re=>rows.map(row=>{
    const value=Number(row.match(re)?.[1]);
    if (!Number.isFinite(value)) throw Error("Missing native benchmark field "+re);
    return value;
  });
  const app=metric(/\bApp=([\d.]+)ms/).sort((a,b)=>a-b);
  if (metric(/\bFPS=\d+\/(\d+)\b/).some(hz=>hz!==expectedHz))
    throw Error("VrApi display rate differs from "+expectedHz+" Hz");
  const sum=(a,b)=>a+b;
  const minimumFps=Math.min(...metric(/FPS=(\d+)\//));
  return {...summary,samples:app.length,appMedianMs:app[Math.floor((app.length-1)/2)],
    appP95Ms:app[Math.ceil(.95*app.length)-1],minimumFps,meetsFpsTarget:minimumFps>=expectedHz,
    stale:metric(/Stale=(\d+)/).reduce(sum),tears:metric(/Tear=(\d+)/).reduce(sum)};
}

// The native schedule is fixed throughout a run. Only the counter casts shadows.
function gpuPasses(log,counter,pairs) {
  const names=counter?["sun.0","post.scene","post_fragment_6"]:["post.scene","post_fragment_6"];
  const passes={left:[],right:[]};
  for (const line of log.split(/\r?\n/).filter(line=>line.includes("NATIVE_GPU "))) {
    const match=line.match(/NATIVE_GPU eye=(left|right) pass=(\d+) name=(\S+) samples=(\d+) unavailable=(\d+) missing=(\d+) p50_ns=(\d+) p95_ns=(\d+)$/);
    if (!match) throw Error("Malformed GPU pass timing");
    const [,eye,id,name]=match;
    const [samples,unavailable,missing,medianNs,p95Ns]=match.slice(4).map(Number);
    if (names[+id]!==name || passes[eye][+id] || !samples || samples+unavailable+missing!==pairs ||
        !Number.isSafeInteger(p95Ns) || p95Ns<medianNs)
      throw Error("Unexpected GPU pass or sample count");
    passes[eye][+id]={name,samples,unavailable,missing,medianNs,p95Ns};
  }
  for (const eye of Object.values(passes))
    if (names.some((_,i)=>!eye[i])) throw Error("Incomplete stereo GPU timings");
  return passes;
}
