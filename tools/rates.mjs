// A functional probe adapts to the runtime. A targeted check must account
// for every focused projection, including rate changes after startup.
export function testHz(value, fallback=null) {
  if (value===undefined) return fallback;
  const hz=Number(value);
  if (!/^[1-9]\d*$/.test(value) || !Number.isSafeInteger(hz) || !Number.isFinite(Math.fround(hz)))
    throw Error("EXACT_XR_TEST_HZ must be a positive whole number");
  return hz;
}

export function rates(log, pairs, expectedHz=null) {
  const cadence=new Map();
  let frames=0;
  for (const [,count,period] of log.matchAll(/Vulkan projection frames=(\d+) period_ns=(\d+) [^\r\n]*focused=true/g)) {
    const hz=Math.round(1e9/Number(period));
    if (!Number.isFinite(hz) || hz<=0 || !Number(count)) throw Error("Invalid projection timing");
    frames+=Number(count);
    cadence.set(hz,(cadence.get(hz) ?? 0)+Number(count));
  }
  if (frames!==pairs) throw Error("Expected "+pairs+" timed focused pairs, got "+frames);
  const display=[...log.matchAll(/XR_DISPLAY hz=([\d.]+)/g)].map(m=>Number(m[1]));
  if (display.some(hz=>!(hz>0 && Number.isFinite(hz)))) throw Error("Invalid display rate");
  const predictedPairsByHz=Object.fromEntries(cadence);
  // A predicted period may span multiple refreshes. Report both. Where
  // the runtime lacks the display extension, only prediction is available.
  const observed=display.length ? display : [...cadence.keys()];
  if (expectedHz!==null && observed.some(hz=>Math.abs(hz-expectedHz)>=0.5))
    throw Error("Requested "+expectedHz+" Hz, observed "+observed.join(", ")+" Hz");
  return {expectedHz,displayHz:display,predictedPairsByHz};
}
