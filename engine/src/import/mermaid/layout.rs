//! A layered layout: ranks, order by barycenter, then places that do not overlap.

use std::collections::VecDeque;

const SPARE: usize = 5_000;

/// The centers of the boxes, and for each link the points it passes on the way.
pub type Placed = (Vec<(f64, f64)>, Vec<Vec<(f64, f64)>>);

/// Centers of boxes `sizes` as (across, along) the flow, joined by `links` of (from, to, ranks),
/// with `gap` between the ranks.
pub fn place(sizes: &[(f64, f64)], links: &[(usize, usize, usize)], gap: f64) -> Placed {
    let count = sizes.len();
    let asked = links;
    let links = acyclic(count, links);
    let mut rank = ranks(count, &links);
    let mut widths: Vec<f64> = sizes.iter().map(|s| s.0).collect();
    let mut near: Vec<[Vec<usize>; 2]> = vec![Default::default(); count];
    let mut lanes = Vec::with_capacity(links.len());
    for &(from, to, _) in &links {
        let mut lane = Vec::new();
        let mut last = from;
        // Long links keep a lane open in the ranks they pass.
        for between in rank[from] + 1..rank[to] {
            if near.len() >= count + SPARE {
                break;
            }
            let dummy = near.len();
            near.push(Default::default());
            rank.push(between);
            widths.push(0.0);
            near[last][1].push(dummy);
            near[dummy][0].push(last);
            last = dummy;
            lane.push(dummy);
        }
        near[last][1].push(to);
        near[to][0].push(last);
        lanes.push(lane);
    }
    let mut layers = vec![Vec::new(); rank.iter().max().map_or(0, |r| r + 1)];
    for (node, r) in rank.iter().enumerate() {
        layers[*r].push(node);
    }
    order(&mut layers, &near);
    let across = coordinates(&layers, &near, &widths);
    let (along, highs) = bands(&layers, sizes, gap);
    let bends = passes(asked, &links, &lanes, |d| {
        let (x, y, half) = (across[d], along[rank[d]], highs[rank[d]] / 2.0);
        [(x, y - half), (x, y + half)]
    });
    ((0..count).map(|n| (across[n], along[rank[n]])).collect(), bends)
}

/// The points each asked link passes: straight through the band of each rank, between the boxes.
fn passes(asked: &[(usize, usize, usize)], links: &[(usize, usize, usize)], lanes: &[Vec<usize>], through: impl Fn(usize) -> [(f64, f64); 2]) -> Vec<Vec<(f64, f64)>> {
    let mut kept = lanes.iter().zip(links);
    let bends = asked.iter().map(|l| {
        if l.0 == l.1 {
            return Vec::new();
        }
        let Some((lane, turned)) = kept.next() else { return Vec::new() };
        let mut points: Vec<_> = lane.iter().flat_map(|d| through(*d)).collect();
        if turned.0 != l.0 {
            points.reverse();
        }
        points
    });
    bends.collect()
}

/// The middle and height of each rank.
fn bands(layers: &[Vec<usize>], sizes: &[(f64, f64)], gap: f64) -> (Vec<f64>, Vec<f64>) {
    let mut top = 0.0;
    let bands = layers.iter().map(|layer| {
        let high = layer.iter().filter_map(|n| sizes.get(*n)).map(|s| s.1).fold(0.0, f64::max);
        let middle = top + high / 2.0;
        top += high + gap;
        (middle, high)
    });
    bands.unzip()
}

/// Turn around the links that close a cycle.
fn acyclic(count: usize, links: &[(usize, usize, usize)]) -> Vec<(usize, usize, usize)> {
    let mut out = vec![Vec::new(); count];
    for (at, l) in links.iter().enumerate() {
        out[l.0].push(at);
    }
    let mut state = vec![0u8; count];
    let mut turned = links.to_vec();
    for start in 0..count {
        let mut stack = vec![(start, 0)];
        while let Some((node, next)) = stack.pop() {
            if next == 0 && state[node] != 0 {
                continue;
            }
            state[node] = 1;
            let Some(&at) = out[node].get(next) else {
                state[node] = 2;
                continue;
            };
            stack.push((node, next + 1));
            let to = links[at].1;
            match state[to] {
                0 => stack.push((to, 0)),
                1 => turned[at] = (to, node, links[at].2),
                _ => {}
            }
        }
    }
    turned.retain(|l| l.0 != l.1);
    turned
}

/// Longest path from the sources.
fn ranks(count: usize, links: &[(usize, usize, usize)]) -> Vec<usize> {
    let mut out = vec![Vec::new(); count];
    let mut waiting = vec![0; count];
    for &(from, to, span) in links {
        out[from].push((to, span));
        waiting[to] += 1;
    }
    let mut ready: VecDeque<_> = (0..count).filter(|n| waiting[*n] == 0).collect();
    let mut rank = vec![0; count];
    while let Some(node) = ready.pop_front() {
        for &(to, span) in &out[node] {
            rank[to] = rank[to].max(rank[node] + span);
            waiting[to] -= 1;
            if waiting[to] == 0 {
                ready.push_back(to);
            }
        }
    }
    rank
}

fn mean(of: &[usize], value: &[f64]) -> Option<f64> {
    (!of.is_empty()).then(|| of.iter().map(|n| value[*n]).sum::<f64>() / of.len() as f64)
}

fn order(layers: &mut [Vec<usize>], near: &[[Vec<usize>; 2]]) {
    let mut at = vec![0.0; near.len()];
    let number = |layer: &[usize], at: &mut [f64]| layer.iter().enumerate().for_each(|(i, n)| at[*n] = i as f64);
    layers.iter().for_each(|l| number(l, &mut at));
    for sweep in 0..8 {
        let side = sweep % 2;
        for step in 0..layers.len() {
            let layer = &mut layers[if side == 0 { step } else { layers.len() - 1 - step }];
            let mut keyed: Vec<_> = layer.iter().map(|n| (mean(&near[*n][side], &at).unwrap_or(at[*n]), *n)).collect();
            keyed.sort_by(|a, b| a.0.total_cmp(&b.0));
            *layer = keyed.into_iter().map(|k| k.1).collect();
            number(layer, &mut at);
        }
    }
}

fn coordinates(layers: &[Vec<usize>], near: &[[Vec<usize>; 2]], widths: &[f64]) -> Vec<f64> {
    let gap = |a: usize, b: usize| (widths[a] + widths[b]) / 2.0 + 40.0;
    let mut x = vec![0.0; near.len()];
    for layer in layers {
        for pair in layer.windows(2) {
            x[pair[1]] = x[pair[0]] + gap(pair[0], pair[1]);
        }
    }
    // Ends going up, so that parents come to rest over their children.
    for sweep in 0..10 {
        let side = 1 - sweep % 2;
        for step in 0..layers.len() {
            let layer = &layers[if side == 0 { step } else { layers.len() - 1 - step }];
            let wish: Vec<_> = layer.iter().map(|n| mean(&near[*n][side], &x).unwrap_or(x[*n])).collect();
            let (mut low, mut high) = (wish.clone(), wish);
            for i in 1..layer.len() {
                low[i] = low[i].max(low[i - 1] + gap(layer[i - 1], layer[i]));
            }
            for i in (1..layer.len()).rev() {
                high[i - 1] = high[i - 1].min(high[i] - gap(layer[i - 1], layer[i]));
            }
            // Both keep the gaps, so their mean does too.
            for (i, n) in layer.iter().enumerate() {
                x[*n] = (low[i] + high[i]) / 2.0;
            }
        }
    }
    x
}
