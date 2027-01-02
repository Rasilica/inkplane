//! Numbers that change over time, and the few keyframes that say the same.

use crate::ease;

/// Two moments this close in seconds are the sides of a jump.
pub const JUMP: f64 = 1e-3;
/// Keyframes looked ahead at for one movement that goes on over several.
const AHEAD: usize = 40;

/// What some numbers are at each moment that was looked at.
#[derive(Debug, Clone, PartialEq)]
pub struct Series {
    pub times: Vec<f64>,
    pub values: Vec<Vec<f64>>,
    /// Moments whose value has nothing to do with the one before.
    pub cuts: Vec<usize>,
}

/// How numbers go on from a keyframe to the next.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pace {
    Line,
    Curve([f64; 4]),
    /// They stay until the next one.
    Hold,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Key {
    pub time: f64,
    pub value: Vec<f64>,
    pub pace: Pace,
}

/// What is known about a whole drawing: when its keyframes are and how it moves between them.
#[derive(Debug, Clone, Default)]
pub struct Score {
    pub marks: Vec<f64>,
    pub curves: Vec<[f64; 4]>,
}

fn is_near(a: &[f64], b: &[f64], slack: f64) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() <= slack)
}

fn mix(a: &[f64], b: &[f64], t: f64) -> Vec<f64> {
    a.iter().zip(b).map(|(a, b)| a + (b - a) * t).collect()
}

impl Series {
    pub fn still(value: Vec<f64>) -> Self {
        Self { times: vec![0.0], values: vec![value], cuts: Vec::new() }
    }

    pub fn new(list: impl Iterator<Item = (f64, Vec<f64>)>) -> Self {
        let (times, values) = list.unzip();
        Self { times, values, cuts: Vec::new() }
    }

    pub fn first(&self) -> &[f64] {
        &self.values[0]
    }

    pub fn is_still(&self, slack: f64) -> bool {
        self.values.iter().all(|v| is_near(v, &self.values[0], slack))
    }

    /// The furthest any of it is from zero.
    pub fn most(&self) -> f64 {
        self.values.iter().flatten().fold(0.0, |most, v| v.abs().max(most))
    }

    pub fn is(&self, value: &[f64]) -> bool {
        self.is_about(value, 1e-6)
    }

    pub fn is_about(&self, value: &[f64], slack: f64) -> bool {
        self.values.iter().all(|v| is_near(v, value, slack))
    }

    pub fn map(&self, change: impl Fn(&[f64]) -> Vec<f64>) -> Self {
        Self { times: self.times.clone(), values: self.values.iter().map(|v| change(v)).collect(), cuts: self.cuts.clone() }
    }

    /// The keyframes nothing is further from than `slack`.
    pub fn keys(&self, score: &Score, slack: f64) -> Vec<Key> {
        let last = self.times.len() - 1;
        let mut out = Vec::new();
        let is_cut = |i: usize| self.cuts.contains(&i) || self.jumps(i, slack);
        let mut from = 0;
        while from < last {
            let end = (from + 1..=last).find(|i| is_cut(*i)).unwrap_or(last + 1);
            self.span(from, end - 1, score, slack, &mut out);
            if end <= last {
                out.push(self.key(end - 1, Pace::Hold));
            }
            from = end;
        }
        out.push(self.key(last, Pace::Hold));
        // One that says what the one before it says anyway.
        out.dedup_by(|next, kept| kept.pace == Pace::Hold && next.pace == Pace::Hold && is_near(&next.value, &kept.value, 0.0));
        if let [.., a, b] = out.as_slice()
            && a.pace == Pace::Hold
            && is_near(&a.value, &b.value, slack)
        {
            out.pop();
        }
        out
    }

    /// Whether the two sides of a moment are further apart than what goes on around them explains.
    fn jumps(&self, at: usize, slack: f64) -> bool {
        let time = |i: usize| self.times[i] - self.times[i - 1];
        let way = |i: usize| self.values[i].iter().zip(&self.values[i - 1]).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
        let speed = |i: Option<usize>| i.filter(|i| (1..self.times.len()).contains(i)).map_or(0.0, |i| way(i) / time(i));
        time(at) <= JUMP * 1.01 && way(at) > slack + 2.0 * JUMP * speed(at.checked_sub(1)).max(speed(Some(at + 1)))
    }

    fn key(&self, at: usize, pace: Pace) -> Key {
        Key { time: self.times[at], value: self.values[at].clone(), pace }
    }

    /// Keyframes from one moment up to another, without the last.
    fn span(&self, mut from: usize, to: usize, score: &Score, slack: f64, out: &mut Vec<Key>) {
        let marks: Vec<usize> = (from..=to).filter(|i| score.marks.iter().any(|m| (m - self.times[*i]).abs() < 1e-6)).collect();
        while from < to {
            let next = marks.partition_point(|m| *m <= from);
            let ends = marks[next..].iter().take(AHEAD).rev().copied();
            let ends: Vec<usize> = if next < marks.len() { ends.collect() } else { vec![to] };
            let found = ends.iter().find_map(|end| self.pace(from, *end, score, slack).map(|pace| (*end, pace)));
            match found {
                Some((end, pace)) => {
                    out.push(self.key(from, pace));
                    from = end;
                }
                None => {
                    let end = ends.last().copied().unwrap_or(to);
                    self.straight(from, end, slack, out);
                    from = end;
                }
            }
        }
    }

    /// The one way all moments between two follow.
    fn pace(&self, from: usize, to: usize, score: &Score, slack: f64) -> Option<Pace> {
        let (a, b) = (&self.values[from], &self.values[to]);
        let (start, length) = (self.times[from], self.times[to] - self.times[from]);
        let fits = |share: &dyn Fn(f64) -> f64| {
            (from + 1..to).all(|i| is_near(&self.values[i], &mix(a, b, share((self.times[i] - start) / length)), slack))
        };
        if is_near(a, b, slack) {
            return fits(&|_| 0.0).then_some(Pace::Hold);
        }
        if fits(&|t| t) {
            return Some(Pace::Line);
        }
        score.curves.iter().find(|c| fits(&|t| ease::curve(**c, t))).map(|c| Pace::Curve(*c))
    }

    /// Straight lines from moment to moment, each as long as it can be.
    fn straight(&self, mut from: usize, to: usize, slack: f64, out: &mut Vec<Key>) {
        while from < to {
            let fits = |end: usize| {
                let (start, length) = (self.times[from], self.times[end] - self.times[from]);
                (from + 1..end).all(|i| is_near(&self.values[i], &mix(&self.values[from], &self.values[end], (self.times[i] - start) / length), slack))
            };
            let mut end = from + 1;
            while end < to && fits(end + 1) {
                end += 1;
            }
            out.push(self.key(from, Pace::Line));
            from = end;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOFT: [f64; 4] = [0.42, 0.0, 0.58, 1.0];

    fn at(keys: &[Key], time: f64) -> f64 {
        let i = keys.iter().rposition(|k| k.time <= time + 1e-9).unwrap_or(0);
        let Some(next) = keys.get(i + 1) else { return keys[i].value[0] };
        let t = (time - keys[i].time) / (next.time - keys[i].time);
        let share = match keys[i].pace {
            Pace::Line => t,
            Pace::Hold => 0.0,
            Pace::Curve(c) => ease::curve(c, t),
        };
        keys[i].value[0] + (next.value[0] - keys[i].value[0]) * share
    }

    fn sampled(value: impl Fn(f64) -> f64, end: f64) -> Series {
        Series::new((0..=(end * 60.0) as usize).map(|i| i as f64 / 60.0).map(|t| (t, vec![value(t)])))
    }

    #[test]
    fn a_movement_comes_back_as_the_keyframes_it_was_made_from() {
        // It rests, goes, and rests, while something else has a keyframe in the middle.
        let series = sampled(|t| 10.0 + 90.0 * ease::curve(SOFT, (t - 0.5).clamp(0.0, 1.0)), 2.0);
        let score = Score { marks: vec![0.0, 0.5, 1.0, 1.5, 2.0], curves: vec![[0.0, 0.0, 1.0, 1.0], SOFT] };
        let keys = series.keys(&score, 0.01);
        let short: Vec<_> = keys.iter().map(|k| (k.time, k.value[0], k.pace)).collect();
        assert_eq!(short, [(0.0, 10.0, Pace::Hold), (0.5, 10.0, Pace::Curve(SOFT)), (1.5, 100.0, Pace::Hold)]);
        assert!(series.is_still(100.0) && !series.is_still(1.0));
        assert_eq!(Series::still(vec![1.0]).keys(&score, 0.1).len(), 1);
    }

    #[test]
    fn what_follows_no_curve_is_near_everywhere_and_jumps_stay_jumps() {
        // What goes on while something else jumps is one movement.
        let times = (0..=60).map(|i| f64::from(i) / 60.0).chain([0.5 - JUMP]);
        let mut times: Vec<f64> = times.collect();
        times.sort_by(f64::total_cmp);
        let fast = Series::new(times.into_iter().map(|t| (t, vec![t * 3000.0])));
        assert_eq!(fast.keys(&Score { marks: vec![0.0, 0.5, 1.0], curves: Vec::new() }, 0.01).len(), 2);

        let wave = sampled(|t| (t * 5.0).sin() * 20.0, 2.0);
        let keys = wave.keys(&Score { marks: vec![0.0, 2.0], curves: vec![SOFT] }, 0.05);
        assert!(keys.len() < 90, "{}", keys.len());
        assert!(wave.times.iter().zip(&wave.values).all(|(t, v)| (at(&keys, *t) - v[0]).abs() < 0.051));

        let mut jump = Series::new([(0.0, 1.0), (0.5, 1.0), (1.0 - JUMP, 1.0), (1.0, 5.0), (1.5, 7.0), (2.0, 3.0)].into_iter().map(|(t, v)| (t, vec![v])));
        let score = Score { marks: vec![0.0, 1.0, 1.5, 2.0], curves: Vec::new() };
        let short = |s: &Series| s.keys(&score, 0.01).iter().map(|k| (k.time, k.value[0], k.pace)).collect::<Vec<_>>();
        assert_eq!(short(&jump), [(0.0, 1.0, Pace::Hold), (1.0, 5.0, Pace::Line), (1.5, 7.0, Pace::Line), (2.0, 3.0, Pace::Hold)]);
        jump.cuts = vec![5];
        assert_eq!(short(&jump)[2..], [(1.5, 7.0, Pace::Hold), (2.0, 3.0, Pace::Hold)]);
    }
}
