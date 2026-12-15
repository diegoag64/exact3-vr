import {test,expect} from "bun:test";
import {rates,testHz} from "./rates.mjs";
const row=(n,period,focused=true)=>"Vulkan projection frames="+n+" period_ns="+period+" cpu_over=0 host_max_us=10 focused="+focused+"\n";
test("compatibility keeps runtime choices, targeted runs verify them",()=>{
  const log=row(1,11111111)+row(180,13888888)+row(89,13888888);
  expect(rates(log,270).predictedPairsByHz).toEqual({90:1,72:269});
  expect(()=>rates(log,270,90)).toThrow("observed 90, 72");
  for (const hz of [72,80,90,120,144]) {
    const s=row(5,11111111,false)+row(270,Math.round(1e9/hz)+8);
    expect(rates(s,270,hz).expectedHz).toBe(hz);
  }
  expect(()=>rates(log,1080)).toThrow();
  expect(()=>rates(row(270,0),270)).toThrow();
});
test("display refresh is distinct from predicted render cadence",()=>{
  const log="XR_DISPLAY hz=119.98\n"+row(270,16666667);
  expect(rates(log,270,120).predictedPairsByHz).toEqual({60:270});
  expect(()=>rates(log+"XR_DISPLAY hz=90\n",270,120)).toThrow();
  expect(()=>rates(log,270,60)).toThrow();
});
test("only benchmarks have a default rate",()=>{
  expect(testHz(undefined)).toBeNull();
  expect(testHz(undefined,90)).toBe(90);
  expect(testHz("144",90)).toBe(144);
  for (const invalid of ["","0","-1","NaN","90 Hz","0.25"]) expect(()=>testHz(invalid)).toThrow();
});
