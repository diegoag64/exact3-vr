// A budget can tolerate absolute noise or a relative drift, whichever is
// larger. Counters like FPS have the opposite direction to elapsed time.
export function regressions(baseline, sample, limits) {
  const failed=[];
  for (const [key,{absolute=0,relative=0,lower=false}] of Object.entries(limits)) {
    const base=baseline[key],value=sample[key];
    if (![base,value].every(Number.isFinite)) throw Error("Missing "+key);
    if (![absolute,relative].every(n=>Number.isFinite(n) && n>=0)) throw Error("Invalid budget "+key);
    const tolerance=Math.max(absolute,Math.abs(base)*relative);
    if (lower ? value < base-tolerance : value > base+tolerance) failed.push(key);
  }
  return failed;
}
