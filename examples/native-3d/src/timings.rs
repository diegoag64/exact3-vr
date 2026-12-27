//! Pass timestamps arrive asynchronously, including after the last render callback.
use crate::{host, Result};
use host::gpu::{Capabilities, Reply, ReplyBody, SubmissionId};
use std::{borrow::Cow, collections::BTreeMap};

pub fn enabled() -> bool {
    option_env!("EXACT_NATIVE_GPU_TIMINGS") == Some("1")
}

pub fn capabilities(base: Capabilities) -> Capabilities {
    if enabled() {
        base | Capabilities::TIMESTAMP_QUERIES
    } else {
        base
    }
}

struct Pass {
    name: Cow<'static, str>,
    times: Vec<u64>,
    unavailable: usize,
}

pub struct Timings {
    generation: u32,
    eyes: [Vec<Pass>; 2],
    // A submission belongs to exactly one eye. Pass ids repeat between eyes.
    pending: BTreeMap<(u64, u32), usize>,
    pairs: usize,
}

impl Timings {
    pub fn new(generation: u32) -> Self {
        Self {
            generation,
            eyes: Default::default(),
            pending: BTreeMap::new(),
            pairs: 0,
        }
    }

    pub fn track(
        &mut self,
        ids: [SubmissionId; 2],
        names: &[Vec<Cow<'static, str>>; 2],
    ) -> Result<()> {
        for (eye, id) in ids.iter().enumerate() {
            let passes = &mut self.eyes[eye];
            if self.pairs == 0 {
                passes.extend(names[eye].iter().map(|name| Pass {
                    name: name.clone(),
                    times: Vec::new(),
                    unavailable: 0,
                }));
            }
            if passes.is_empty() || !passes.iter().map(|p| &p.name).eq(&names[eye]) {
                return Err("missing or changing native GPU schedule".into());
            }
            for pass in 0..passes.len() {
                self.pending.insert((id.0, pass as u32), eye);
            }
        }
        self.pairs += 1;
        Ok(())
    }

    pub fn observe(&mut self, reply: &Reply) {
        if reply.generation != self.generation {
            return;
        }
        if let ReplyBody::PassTime { pass, nanos } = reply.body {
            // Ignore warmups, other submissions and duplicate timestamps.
            if let Some(eye) = self.pending.remove(&(reply.submission.0, pass)) {
                let entry = &mut self.eyes[eye][pass as usize];
                match nanos {
                    Some(ns) => entry.times.push(ns),
                    None => entry.unavailable += 1,
                }
            }
        }
    }

    pub fn report(mut self) -> Result<()> {
        if self.pairs == 0 {
            return Err("no measured stereo pairs".into());
        }
        for (eye, passes) in ["left", "right"].into_iter().zip(&mut self.eyes) {
            for (pass, entry) in passes.iter_mut().enumerate() {
                let times = &mut entry.times;
                let count = times.len();
                let unavailable = entry.unavailable;
                let missing = self.pairs - count - unavailable;
                if count == 0 {
                    return Err(format!("no GPU timings for {eye} {} ({unavailable} unavailable, {missing} missing)", entry.name).into());
                }
                times.sort_unstable();
                host::log(false, &format!(
                    "NATIVE_GPU eye={eye} pass={pass} name={} samples={count} unavailable={unavailable} missing={missing} p50_ns={} p95_ns={}",
                    entry.name, times[(count-1)/2], times[(count*95).div_ceil(100)-1]
                ));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delayed_timestamps_match_only_the_measured_eye_pass_and_generation() {
        let mut t = Timings::new(3);
        let names = ["scene", "post"].map(Cow::Borrowed).to_vec();
        let names = [names.clone(), names];
        for ids in [[11, 12], [15, 16]] {
            t.track(ids.map(SubmissionId), &names).unwrap();
        }
        let reply = |generation, id, pass, nanos| Reply {
            generation,
            submission: SubmissionId(id),
            body: ReplyBody::PassTime { pass, nanos },
        };
        t.observe(&reply(2, 12, 1, Some(99)));
        t.observe(&reply(3, 10, 1, Some(99)));
        t.observe(&reply(3, 15, 0, None));
        t.observe(&reply(3, 15, 0, Some(99)));
        t.observe(&reply(3, 12, 1, Some(27)));
        t.observe(&reply(3, 11, 0, Some(41)));
        assert_eq!(t.eyes[1][1].times, [27]);
        assert_eq!(t.eyes[0][0].times, [41]);
        assert_eq!(t.eyes[0][0].unavailable, 1);
        assert_eq!(t.pending.len(), 5);
        assert!(t.report().is_err());
    }
}
