//! Vector networks and outlines as the format stores them: little-endian blobs.

use crate::node::{Network, Region, Segment, Vertex};
use kurbo::{BezPath, PathEl, Point};

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn u32(&mut self) -> Option<u32> {
        let (head, rest) = self.0.split_first_chunk::<4>()?;
        self.0 = rest;
        Some(u32::from_le_bytes(*head))
    }

    fn f32(&mut self) -> Option<f64> {
        let value = f32::from_bits(self.u32()?);
        value.is_finite().then_some(value.into())
    }

    fn point(&mut self) -> Option<Point> {
        Some(Point::new(self.f32()?, self.f32()?))
    }

    /// A count that the remaining bytes can hold at `size` bytes each.
    fn count(&mut self, size: usize) -> Option<usize> {
        let count = self.u32()? as usize;
        (count.checked_mul(size)? <= self.0.len()).then_some(count)
    }
}

/// Decode a network. `None` for a damaged blob; the raw record then keeps it.
pub fn decode(blob: &[u8]) -> Option<Network> {
    let mut r = Reader(blob);
    let (vertices, segments, regions) = (r.u32()? as usize, r.u32()? as usize, r.u32()? as usize);
    let needed = vertices.checked_mul(12)?.checked_add(segments.checked_mul(28)?)?;
    if needed > r.0.len() || regions > r.0.len() / 8 {
        return None;
    }
    let mut out = Network::default();
    for _ in 0..vertices {
        out.vertices.push(Vertex { style: r.u32()?, at: r.point()? });
    }
    for _ in 0..segments {
        let segment = Segment {
            style: r.u32()?,
            start: r.u32()?,
            start_handle: r.point()?,
            end: r.u32()?,
            end_handle: r.point()?,
        };
        if segment.start.max(segment.end) as usize >= vertices {
            return None;
        }
        out.segments.push(segment);
    }
    for _ in 0..regions {
        let word = r.u32()?;
        let mut loops = Vec::new();
        for _ in 0..r.count(4)? {
            let mut edges = Vec::new();
            for _ in 0..r.count(4)? {
                edges.push(r.u32().filter(|e| (*e as usize) < segments)?);
            }
            loops.push(edges);
        }
        out.regions.push(Region { style: word >> 1, even_odd: word & 1 == 0, loops });
    }
    Some(out)
}

pub fn encode(network: &Network) -> Vec<u8> {
    let mut out = Vec::new();
    let word = |out: &mut Vec<u8>, v: u32| out.extend(v.to_le_bytes());
    let point = |out: &mut Vec<u8>, p: Point| {
        out.extend((p.x as f32).to_le_bytes());
        out.extend((p.y as f32).to_le_bytes());
    };
    word(&mut out, network.vertices.len() as u32);
    word(&mut out, network.segments.len() as u32);
    word(&mut out, network.regions.len() as u32);
    for v in &network.vertices {
        word(&mut out, v.style);
        point(&mut out, v.at);
    }
    for s in &network.segments {
        word(&mut out, s.style);
        word(&mut out, s.start);
        point(&mut out, s.start_handle);
        word(&mut out, s.end);
        point(&mut out, s.end_handle);
    }
    for r in &network.regions {
        word(&mut out, r.style << 1 | u32::from(!r.even_odd));
        word(&mut out, r.loops.len() as u32);
        for edges in &r.loops {
            word(&mut out, edges.len() as u32);
            edges.iter().for_each(|e| word(&mut out, *e));
        }
    }
    out
}

/// Decode an outline: one opcode byte and its coordinates, repeated.
pub fn decode_commands(blob: &[u8]) -> Option<BezPath> {
    let mut path = BezPath::new();
    let mut r = Reader(blob);
    while let Some((&op, rest)) = r.0.split_first() {
        r.0 = rest;
        let element = match op {
            0 => PathEl::ClosePath,
            1 => PathEl::MoveTo(r.point()?),
            2 => PathEl::LineTo(r.point()?),
            3 => PathEl::QuadTo(r.point()?, r.point()?),
            4 => PathEl::CurveTo(r.point()?, r.point()?, r.point()?),
            _ => return None,
        };
        // Kurbo requires every subpath to begin with a move.
        match element {
            PathEl::MoveTo(_) => path.push(element),
            PathEl::ClosePath if path.elements().last() == Some(&PathEl::ClosePath) => {}
            _ if path.elements().is_empty() => return None,
            _ => path.push(element),
        }
    }
    Some(path)
}

pub fn encode_commands(path: &BezPath) -> Vec<u8> {
    let mut out = Vec::new();
    for element in path.elements() {
        let (op, points): (u8, &[Point]) = match element {
            PathEl::ClosePath => (0, &[]),
            PathEl::MoveTo(p) => (1, &[*p]),
            PathEl::LineTo(p) => (2, &[*p]),
            PathEl::QuadTo(a, b) => (3, &[*a, *b]),
            PathEl::CurveTo(a, b, c) => (4, &[*a, *b, *c]),
        };
        out.push(op);
        for p in points {
            out.extend((p.x as f32).to_le_bytes());
            out.extend((p.y as f32).to_le_bytes());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn triangle() -> Network {
        let v = |x, y| Vertex { at: Point::new(x, y), style: 0 };
        let s = |start, end| Segment { start, end, start_handle: Point::new(1.0, 2.0), ..Segment::default() };
        Network {
            vertices: vec![v(0.0, 0.0), v(10.0, 0.0), v(5.0, 8.0)],
            segments: vec![s(0, 1), s(1, 2), s(2, 0)],
            regions: vec![Region { style: 3, even_odd: true, loops: vec![vec![0, 1, 2]] }],
            ..Network::default()
        }
    }

    #[test]
    fn network_blob_round_trips() {
        assert_eq!(decode(&encode(&triangle())), Some(triangle()));
    }

    #[test]
    fn damaged_blobs_are_refused_without_large_allocations() {
        let good = encode(&triangle());
        for cut in 0..good.len() {
            assert!(decode(&good[..cut]).is_none(), "cut at {cut}");
        }
        assert!(decode(&[0xff; 12]).is_none());
        let mut dangling = triangle();
        dangling.segments[0].end = 9;
        assert!(decode(&encode(&dangling)).is_none());
        assert!(decode_commands(&[2, 0, 0, 0, 0, 0, 0, 0, 0]).is_none());
        assert!(decode_commands(&[9]).is_none());
    }

    #[test]
    fn commands_round_trip() {
        let path = BezPath::from_svg("M0 0 L10 0 Q12 5 10 10 C8 12 2 12 0 10 Z").unwrap();
        assert_eq!(decode_commands(&encode_commands(&path)).unwrap(), path);
    }
}
