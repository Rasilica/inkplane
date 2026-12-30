//! One feature is lowered to three adjacent items: image, heading and body.
use super::*;
use std::hash::{DefaultHasher, Hash, Hasher};

pub(super) fn stamp(item: &Value) -> u64 {
    // Local capture identity only. Never put the data URL in a feedback key.
    let mut h = DefaultHasher::new();
    for field in ["src", "height", "text"] {
        item[field].hash(&mut h);
    }
    h.finish()
}

pub(super) struct Pair {
    pub start: usize,
    pub image_x: i32,
    pub image_width: i32,
    pub text_x: i32,
    pub text_width: i32,
    pub text_y: i32,
    pub bottom: i32,
    pub report: Value,
}

fn needed(i: &Item, size: i32, samples: Option<&BTreeMap<String, Measurement>>) -> i32 {
    let em = samples
        .and_then(|m| m.get(&i.id))
        .map_or_else(|| estimated_em(&i.text), |m| m.em);
    (em * size as f64).ceil() as i32
}

fn fit(width: i32, gap: i32, share: i32, required: i32) -> (i32, &'static str) {
    if width < 600 {
        return (width, "narrow");
    }
    let usable = width - gap;
    let text = usable - usable * share / 100;
    if required <= text {
        return (text, "none");
    }
    if required <= usable - 240 {
        return (required, "widen");
    }
    (width, "stack")
}

impl Pair {
    pub fn new(
        b: &Brief,
        t: &Tokens,
        index: usize,
        y: i32,
        style: usize,
        samples: Option<&BTreeMap<String, Measurement>>,
    ) -> Self {
        let pad = i32::from(t.padding);
        let width = i32::from(b.width) - 2 * pad;
        let gap = i32::from(t.gap);
        let sys = b.system.unwrap();
        let height = i32::from(b.items[index].height.unwrap());
        let heading = sys.section_heading();
        let required = needed(&b.items[index + 1], heading, samples).max(needed(
            &b.items[index + 2],
            sys.body,
            samples,
        ));
        let share = [55, 60, 38][style];
        let (text_width, change) = fit(width, gap, share, required);
        let (initial, _) = fit(width, gap, share, 0);
        let stacked = text_width == width;
        let right = (style == 0)
            ^ (b.items[..index]
                .iter()
                .filter(|i| i.role == "image")
                .count()
                % 2
                == 1);
        let layout = if stacked {
            "above"
        } else if right {
            "right"
        } else {
            "left"
        };
        let image_width = if stacked {
            width
        } else {
            width - gap - text_width
        };
        let (image_x, text_x) = if stacked {
            (pad, pad)
        } else if right {
            (pad + text_width + gap, pad)
        } else {
            (pad, pad + image_width + gap)
        };
        let bottom = y + height + gap;
        let text_y = if stacked {
            bottom
        } else {
            y + (height - heading - gap - sys.body) / 2
        };
        let report = json!({"layout":layout,"quality":{"before":(required-initial).max(0),"after":(required-text_width).max(0),"change":change}});
        Self {
            start: index,
            image_x,
            image_width,
            text_x,
            text_width,
            text_y,
            bottom,
            report,
        }
    }

    pub fn open(&self, html: &mut String, gap: i32) {
        let id = self.start;
        if self.image_x != self.text_x {
            let direction = if self.image_x > self.text_x {
                "row-reverse"
            } else {
                "row"
            };
            let w = self.image_width;
            let min = w + gap + self.text_width;
            html.push_str(&format!("<style>@container (min-width:{min}px){{.pair{id}{{flex-direction:{direction};align-items:center}}.pair{id}>div:first-child{{flex:0 0 {w}px}}.pair{id}>div:last-child{{flex:1;min-width:0}}}}</style>"));
        }
        html.push_str(&format!("<style>:where(.pair{id}){{flex-direction:column}}</style><div class='pair{id}' style='grid-column:1/-1;display:flex;gap:{gap}px'><div style='line-height:0'>"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preserves_image_floor_and_text_space() {
        assert_eq!(fit(599, 20, 60, 20), (599, "narrow"));
        assert_eq!(fit(620, 20, 60, 240), (240, "none"));
        assert_eq!(fit(620, 20, 60, 360), (360, "widen"));
        assert_eq!(fit(620, 20, 60, 361), (620, "stack"));
    }
}
