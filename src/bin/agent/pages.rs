//! Apply one reference frame's visual system to an ordered set of new pages.
use super::*;

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Request {
    reference: Value,
    #[serde(default)]
    reference_frame: usize,
    #[serde(default = "desktop")]
    width: u16,
    pages: Vec<Page>,
    #[serde(default)]
    refine: bool,
    feedback: Option<Vec<Capture>>,
}
fn desktop() -> u16 {
    1440
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Page {
    id: String,
    items: Option<Vec<Value>>,
    prompt: Option<String>,
}
impl Page {
    fn content(self) -> Result<Value> {
        match (self.items, self.prompt) {
            (Some(items), None) if items.iter().all(|i| i.is_object() && i["role"] != "image") => {
                Ok(Value::Array(items))
            }
            (None, Some(prompt)) => Ok(starter::expand(json!({"prompt":prompt}))?["items"].take()),
            _ => Err("expected a starter prompt or text, card and button items"),
        }
    }
}

fn parse(input: Value) -> Result<Request> {
    if !input.is_object()
        || input
            .get("feedback")
            .is_some_and(|v| !v.as_array().is_some_and(|a| a.iter().all(Value::is_object)))
        || input["pages"].as_array().is_some_and(|a| {
            a.iter().any(|p| {
                !p.is_object()
                    || p.get("items").is_some_and(Value::is_null)
                    || p.get("prompt").is_some_and(Value::is_null)
            })
        })
    {
        return Err("expected a page set");
    }
    let req: Request = serde_json::from_value(input).map_err(|_| "invalid page set")?;
    if !(320..=1920).contains(&req.width)
        || !(2..=8).contains(&req.pages.len())
        || req
            .pages
            .iter()
            .enumerate()
            .any(|(n, p)| !valid_id(&p.id) || req.pages[..n].iter().any(|prev| prev.id == p.id))
    {
        return Err("expected width 320-1920 and 2-8 unique page IDs");
    }
    if req
        .feedback
        .as_ref()
        .is_some_and(|v| v.len() != req.pages.len())
    {
        return Err("expected one capture per page");
    }
    Ok(req)
}

#[derive(Serialize)]
struct Finding {
    id: String,
    rule: &'static str,
    actual: i32,
    target: i32,
}

fn heading_target(body: i32) -> i32 {
    (body * 3 + 1) / 2
}
fn card_target(body: i32) -> i32 {
    (body * 6 + 4) / 5
}

// Read final layer sizes: fitting a label may have reduced it below the system size.
fn audit(items: &[Value], output: &Value, body: i32) -> Vec<Finding> {
    let layers = &output["project"]["frames"][0]["layers"];
    let ids = &output["reports"][0]["layers"];
    let mut findings = vec![];
    let mut run = 0usize;
    for (index, item) in items.iter().enumerate() {
        let id = item["id"].as_str().unwrap();
        let start = ids[id][0].as_u64().unwrap() as usize;
        let size = |offset: usize| {
            let layer = &layers[start + offset];
            layer["style"]["fontSize"]
                .as_i64()
                .or_else(|| layer["h"].as_i64())
                .unwrap() as i32
        };
        let mut check = |rule, actual, target| {
            if actual < target {
                findings.push(Finding {
                    id: id.into(),
                    rule,
                    actual,
                    target,
                });
            }
        };
        match item["role"].as_str().unwrap() {
            "heading" => check("heading", size(0), heading_target(body)),
            "body" => check("body", size(0), body),
            "button" => {
                check("buttonHeight", size(0), 44);
                check("label", size(1), body);
            }
            "card" => {
                check("cardHeading", size(0), card_target(body));
                check("body", size(1), body);
                check("buttonHeight", size(2), 44);
                check("label", size(3), body);
                run += 1;
                if items
                    .get(index + 1)
                    .is_none_or(|next| next["role"] != "card")
                {
                    // Four layers per card. Only suggest pairs when all rows can be filled.
                    let can_pair = run >= 4 && run.is_multiple_of(2);
                    if can_pair
                        && layers[start]["y"] != layers[start - 4]["y"]
                        && layers[start - 4]["y"] == layers[start - 12]["y"]
                    {
                        check("lastRow", 1, 2);
                    }
                    run = 0;
                }
            }
            _ => {}
        }
    }
    findings
}

fn improves(previous: &[Finding], next: &[Finding], best: &Value, candidate: &Value) -> bool {
    let warnings = best["reports"][0]["issues"].as_array().unwrap();
    next.len() < previous.len()
        && candidate["reports"][0]["issues"]
            .as_array()
            .unwrap()
            .iter()
            .all(|i| warnings.contains(i))
        && next.iter().all(|new| {
            previous
                .iter()
                .any(|old| old.id == new.id && old.rule == new.rule && old.actual <= new.actual)
        })
}

fn refine(mut brief: Value, system: System, enabled: bool) -> Result<Value> {
    let mut best = build(brief.clone(), Mode::Pages)?.0;
    let items = brief["items"].as_array().unwrap();
    let initial = audit(items, &best, system.body);
    let mut chosen = None;
    let mut original = None;
    if enabled && !initial.is_empty() {
        let grid = items.iter().any(|i| i["role"] == "card");
        let revised = System {
            heading: system.heading.max(heading_target(system.body)),
            card_heading: Some(system.card_heading.unwrap().max(card_target(system.body))),
            button_height: system.button_height.max(44),
            ..system
        };
        for columns in (1..=if grid { system.columns } else { 1 }).rev() {
            brief["system"] = json!(System { columns, ..revised });
            brief["optimize"] = json!(false);
            let candidate = match build(brief.clone(), Mode::Pages) {
                Err("fitted height exceeds 4096") => continue,
                other => other?.0,
            };
            let checks = audit(brief["items"].as_array().unwrap(), &candidate, system.body);
            let remaining = chosen.as_ref().unwrap_or(&initial);
            if improves(remaining, &checks, &best, &candidate) {
                if original.is_none() {
                    let frame = &best["project"]["frames"][0];
                    original = Some(
                        json!({"width":frame["width"],"height":frame["height"],"html":best["html"]}),
                    );
                }
                best = candidate;
                let clean = checks.is_empty();
                chosen = Some(checks);
                if clean {
                    break;
                }
            }
        }
    }
    if let Some(preview) = original {
        best["reports"][0]["original"] = preview;
    }
    let remaining = chosen.as_ref().unwrap_or(&initial);
    best["reports"][0]["quality"] = json!({"before":initial,"after":remaining});
    Ok(best)
}

pub(crate) fn pages(input: Value) -> Result<Value> {
    let req = parse(input)?;
    let info = reference_style(req.reference, req.reference_frame)?;
    let mut system: System =
        serde_json::from_value(info["system"].clone()).map_err(|_| "invalid reference system")?;
    system.fit_height = true;
    system.card_heading = Some(system.heading.min(24));
    let base = json!({"width":req.width,"height":64,"system":system,"variants":info["variants"],"repair":true,"optimize":true});
    let mut views = Vec::new();
    let mut frames = Vec::new();
    let mut warnings = 0;
    let (mut before, mut after) = (0, 0);
    let mut tokens = Value::Null;
    let measured = req.feedback.is_some();
    let mut feedback = req.feedback.unwrap_or_default().into_iter();
    for page in req.pages {
        let mut brief = base.clone();
        let id = page.id.clone();
        let mut key = json!([id, req.width, system, info["variants"]]).to_string();
        if req.refine {
            key.push_str("-refine");
        }
        brief["items"] = page.content()?;
        if let Some(capture) = feedback.next() {
            capture.apply(&key, &mut brief)?;
        }
        let mut out = refine(brief, system, req.refine)?;
        let frame = out["project"]["frames"][0].take();
        let mut view = out["reports"][0].take();
        before += view["quality"]["before"].as_array().unwrap().len();
        after += view["quality"]["after"].as_array().unwrap().len();
        view["system"] = out["system"].take();
        view["id"] = json!(id);
        view["key"] = json!(key);
        view["width"] = json!(req.width);
        view["height"] = frame["height"].clone();
        view["html"] = out["html"].take();
        warnings += view["issues"].as_array().unwrap().len();
        frames.push(frame);
        views.push(view);
        tokens = out["tokens"][0].take();
    }
    Ok(
        json!({"project":{"version":2,"active":0,"frames":frames},"tokens":tokens,"system":system,"views":views,"warnings":warnings + if req.refine {after}else{0},"quality":{"refine":req.refine,"before":before,"after":after},"measured":measured}),
    )
}

// Replace only existing spaces so the editable layer retains its byte budget.
pub(super) fn wrap(text: &str, width: i32, size: i32) -> String {
    let mut result = String::with_capacity(text.len());
    let mut used = 0.;
    let space = estimated_em(" ");
    let limit = f64::from(width) / f64::from(size);
    for (i, word) in text.split(' ').enumerate() {
        let em = estimated_em(word);
        if i != 0 {
            if used > 0. && !word.is_empty() && used + space + em > limit {
                result.push('\n');
                used = 0.;
            } else {
                result.push(' ');
                used += space;
            }
        }
        used += em;
        result.push_str(word);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrapping_keeps_spaces_and_indivisible_words() {
        for text in [
            "첫  책 만들기",
            "  긴 단어  ",
            "Weekend printing",
            "WWWWWWWWWW",
        ] {
            let wrapped = wrap(text, 64, 16);
            assert_eq!(wrapped.replace('\n', " "), text);
            assert_eq!(wrapped.len(), text.len());
        }
        assert_eq!(wrap("서울 공방", 64, 16), "서울\n공방");
        assert_eq!(wrap("WWWWWWWWWW", 64, 16), "WWWWWWWWWW");
    }

    #[test]
    fn fewer_findings_cannot_hide_new_clipping_or_smaller_text() {
        let title = |actual| Finding {
            id: "title".into(),
            rule: "heading",
            actual,
            target: 27,
        };
        let issues = |list: Value| json!({"reports":[{"issues":list}]});
        let clean = issues(json!([]));
        let old = [
            title(20),
            Finding {
                id: "buy".into(),
                rule: "buttonHeight",
                actual: 40,
                target: 44,
            },
        ];
        assert!(improves(&old, &[title(21)], &clean, &clean));
        assert!(!improves(&old, &[title(19)], &clean, &clean));
        assert!(!improves(
            &old,
            &[],
            &clean,
            &issues(json!(["title.clipped"]))
        ));
        assert!(!improves(&old, &old, &clean, &clean));
    }
}
