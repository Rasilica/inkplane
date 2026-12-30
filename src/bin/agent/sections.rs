//! Lower a semantic section plan to ordinary editable design items.
use super::*;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Content {
    label: String,
    title: String,
    intro: String,
    sections: Vec<Value>,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
enum Block {
    Feature {
        id: String,
        src: String,
        alt: String,
        height: u16,
        title: String,
        body: String,
    },
    Story {
        id: String,
        title: String,
        body: String,
    },
    Action {
        id: String,
        text: String,
    },
    Choices {
        id: String,
        title: String,
        cards: Vec<starter::Card>,
    },
}

pub(super) struct Section {
    id: String,
    kind: &'static str,
    items: Vec<Value>,
}

impl Section {
    fn parse(raw: Value) -> Result<Self> {
        if !raw.is_object()
            || raw["cards"]
                .as_array()
                .is_some_and(|a| a.iter().any(|v| !v.is_object()))
        {
            return Err("expected section and card objects");
        }
        let block: Block = serde_json::from_value(raw).map_err(|_| "invalid section")?;
        let heading = |id: &str, text: &str| json!({"id":format!("s-{id}-title"),"role":"heading","text":text});
        let (id, kind, items) = match block {
            Block::Feature {
                id,
                src,
                alt,
                height,
                title,
                body,
            } => {
                if !(120..=640).contains(&height) {
                    return Err("expected feature height 120-640");
                }
                let items = vec![
                    json!({"id":format!("s-{id}-image"),"role":"image","text":alt,"src":src,"height":height}),
                    heading(&id, &title),
                    json!({"id":format!("s-{id}-body"),"role":"body","text":body}),
                ];
                (id, "feature", items)
            }
            Block::Story { id, title, body } => {
                let items = vec![
                    heading(&id, &title),
                    json!({"id":format!("s-{id}-body"),"role":"body","text":body}),
                ];
                (id, "story", items)
            }
            Block::Action { id, text } => {
                let item = json!({"id":format!("s-{id}-action"),"role":"button","text":text});
                (id, "action", vec![item])
            }
            Block::Choices { id, title, cards } => {
                if !(1..=4).contains(&cards.len()) {
                    return Err("expected 1-4 choices");
                }
                let mut items = vec![heading(&id, &title)];
                for (n, c) in cards.into_iter().enumerate() {
                    items.push(json!({"id":format!("option-{id}-{}",n+1),"role":"card","text":c.name,"description":c.description,"action":c.action,"icon":"→"}));
                }
                (id, "choices", items)
            }
        };
        if !valid_id(&id) || id.len() > 32 {
            return Err("invalid section id");
        }
        Ok(Self { id, kind, items })
    }

    fn report(&self, view: &Value, frame: &Value) -> Value {
        let ids: Vec<_> = self
            .items
            .iter()
            .map(|i| i["id"].as_str().unwrap())
            .collect();
        let layers: Vec<_> = ids
            .iter()
            .flat_map(|id| view["layers"][id].as_array().unwrap())
            .collect();
        let mut info = json!({"id":self.id,"kind":self.kind,"items":ids,"layers":layers});
        if self.kind == "feature" {
            let layout = &view["features"][ids[0]];
            info["layout"] = layout["layout"].clone();
            info["quality"] = layout["quality"].clone();
        }
        if self.kind == "choices" {
            let y = |id: &str| {
                frame["layers"][view["layers"][id][0].as_u64().unwrap() as usize]["y"]
                    .as_i64()
                    .unwrap()
            };
            info["columns"] = json!(ids[1..].iter().take_while(|id| y(id) == y(ids[1])).count());
        }
        info
    }
}

pub(super) fn parse(content: Value, dark: bool, count: i32) -> Result<(Value, Vec<Section>)> {
    let c: Content = serde_json::from_value(content)
        .map_err(|_| "expected header and sections without cards")?;
    if !(1..=6).contains(&c.sections.len()) {
        return Err("expected 1-6 sections");
    }
    let mut sections: Vec<Section> = vec![];
    let mut bytes = 0;
    for raw in c.sections {
        bytes += raw["src"].as_str().map_or(0, str::len);
        if bytes > 1024 * 1024 {
            return Err("feature image URLs exceed 1 MiB");
        }
        let s = Section::parse(raw)?;
        if sections.iter().any(|prev| prev.id == s.id) {
            return Err("duplicate section id");
        }
        sections.push(s);
    }
    Ok((
        starter::screen(&c.label, &c.title, &c.intro, &[], dark, count),
        sections,
    ))
}

pub(super) fn plan(sections: &[Section], style: usize) -> Vec<&Section> {
    let kinds = [
        ["action", "choices", "story"],
        ["story", "choices", "action"],
        ["choices", "action", "story"],
    ][style];
    let mut order: Vec<_> = sections.iter().collect();
    order.sort_by_key(|s| {
        let kind = if s.kind == "feature" { "story" } else { s.kind };
        kinds.iter().position(|k| *k == kind)
    });
    order
}

pub(super) fn append(order: &[&Section], brief: &mut Value, key: &mut String) {
    let items = brief["items"].as_array_mut().unwrap();
    for s in order {
        key.push_str(&format!(":{}:{}:{}", s.kind, s.id, s.items.len()));
        if s.kind == "feature" {
            key.push_str(&format!(":{:x}", feature::stamp(&s.items[0])));
        }
        items.extend(s.items.iter().cloned());
    }
}

pub(super) fn describe(order: &[&Section], view: &mut Value, frame: &Value) {
    let reports: Vec<_> = order.iter().map(|s| s.report(view, frame)).collect();
    view["columns"] = json!(
        reports
            .iter()
            .filter_map(|r| r["columns"].as_u64())
            .max()
            .unwrap_or(0)
    );
    view.as_object_mut().unwrap().remove("features");
    view["sections"] = Value::Array(reports);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn respects_order_within_kind() {
        let (_, sections) = parse(
            json!({"label":"a","title":"b","intro":"c","sections":[
            {"id":"b","kind":"action","text":"B"},{"id":"a","kind":"action","text":"A"}]}),
            false,
            3,
        )
        .unwrap();
        for style in 0..3 {
            assert_eq!(plan(&sections, style)[0].id, "b");
        }
    }
}
