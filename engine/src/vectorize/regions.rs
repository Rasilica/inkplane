//! 4-connected regions, with small ones merged into the neighbour they touch most.

use rustc_hash::FxHashMap;
use std::collections::BTreeSet;

pub(super) struct Regions {
    pub width: usize,
    pub height: usize,
    /// Region of each pixel.
    pub ids: Vec<u32>,
    /// Palette label of each region.
    pub label: Vec<u32>,
    pub area: Vec<usize>,
}

pub(super) fn regions(labels: &[u32], width: usize, height: usize, min_area: usize) -> Regions {
    let mut map = components(labels, width, height);
    if min_area > 1 {
        let merged = merge_small(&map, min_area);
        let joined: Vec<u32> = map.ids.iter().map(|&i| map.label[merged[i as usize]]).collect();
        map = components(&joined, width, height);
    }
    map
}

fn components(labels: &[u32], width: usize, height: usize) -> Regions {
    let mut ids = vec![u32::MAX; labels.len()];
    let (mut label, mut area, mut stack) = (Vec::new(), Vec::new(), Vec::new());
    for start in 0..labels.len() {
        if ids[start] != u32::MAX {
            continue;
        }
        let (id, own) = (label.len() as u32, labels[start]);
        let mut size = 0;
        ids[start] = id;
        stack.push(start);
        while let Some(i) = stack.pop() {
            size += 1;
            let (x, y) = (i % width, i / width);
            let near = [(x > 0, i.wrapping_sub(1)), (x + 1 < width, i + 1), (y > 0, i.wrapping_sub(width)), (y + 1 < height, i + width)];
            for (inside, j) in near {
                if inside && ids[j] == u32::MAX && labels[j] == own {
                    ids[j] = id;
                    stack.push(j);
                }
            }
        }
        label.push(own);
        area.push(size);
    }
    Regions { width, height, ids, label, area }
}

/// Shared border length between touching regions.
fn adjacency(map: &Regions) -> Vec<FxHashMap<usize, usize>> {
    let mut near = vec![FxHashMap::default(); map.label.len()];
    let mut touch = |a: u32, b: u32| {
        if a != b {
            *near[a as usize].entry(b as usize).or_insert(0) += 1;
            *near[b as usize].entry(a as usize).or_insert(0) += 1;
        }
    };
    for (i, &id) in map.ids.iter().enumerate() {
        if (i + 1) % map.width != 0 {
            touch(id, map.ids[i + 1]);
        }
        if let Some(&below) = map.ids.get(i + map.width) {
            touch(id, below);
        }
    }
    near
}

/// For each region, the region it ends up in.
fn merge_small(map: &Regions, min_area: usize) -> Vec<usize> {
    let mut near = adjacency(map);
    let mut area = map.area.clone();
    let mut parent: Vec<usize> = (0..area.len()).collect();
    let mut queue: BTreeSet<(usize, usize)> =
        area.iter().enumerate().filter(|(_, a)| **a < min_area).map(|(i, &a)| (a, i)).collect();
    while let Some((_, small)) = queue.pop_first() {
        let Some((&host, _)) = near[small].iter().max_by_key(|&(&i, &n)| (n, area[i], i)) else { continue };
        queue.remove(&(area[host], host));
        // Fold the small region's table into the host's; tiny tables keep this cheap.
        let table = std::mem::take(&mut near[small]);
        near[host].remove(&small);
        for (other, n) in table.into_iter().filter(|&(other, _)| other != host) {
            near[other].remove(&small);
            *near[other].entry(host).or_insert(0) += n;
            *near[host].entry(other).or_insert(0) += n;
        }
        parent[small] = host;
        area[host] += area[small];
        if area[host] < min_area {
            queue.insert((area[host], host));
        }
    }
    (0..parent.len())
        .map(|mut i| {
            while parent[i] != i {
                i = parent[i];
            }
            i
        })
        .collect()
}
