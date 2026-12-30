use super::*;

pub(super) fn expand(input: Value) -> Result<Value> {
    let Some(prompt) = input.get("prompt") else {
        return Ok(input);
    };
    let text = prompt.as_str().ok_or("expected prompt text")?;
    if input.as_object().unwrap().len() != 1
        || text.len() > 1024
        || text.chars().any(char::is_control)
    {
        return Err("send a single short prompt");
    }
    let parts = text.split('"').collect::<Vec<_>>();
    let lower = match parts.as_slice() {
        [raw] => raw.to_lowercase(),
        [a, _, b] => format!("{a} {b}").to_lowercase(),
        _ => return Err("use one quoted title"),
    };
    let has = |word: &str| lower.contains(word);
    let pricing = has("pricing") || has("요금");
    let workshop = has("workshop") || has("워크숍") || has("워크샵");
    let saas = has("saas") || has("서비스 소개");
    let dashboard = has("dashboard") || has("대시보드");
    let shop = has("쇼핑몰") || has("storefront") || lower.split_whitespace().any(|w| w == "shop");
    if [pricing, workshop, saas, dashboard, shop]
        .into_iter()
        .filter(|x| *x)
        .count()
        != 1
    {
        return Err("choose one of pricing, workshop, SaaS, dashboard or shop");
    }
    let ko = text.chars().any(|c| ('가'..='힣').contains(&c));
    let dark = has("dark") || has("어두") || has("다크");
    let columns = (1..=4)
        .find(|n| {
            has(&format!("{n}열")) || has(&format!("{n} column")) || has(&format!("{n}-column"))
        })
        .unwrap_or(3);
    let (heading, body, cards) = match (pricing, ko) {
        (_, true) if saas => (
            "팀의 일을 한곳에서",
            "기획부터 출시까지 함께하세요.",
            [
                ("기획", "우선순위와 일정 정리", "보드 만들기"),
                ("검토", "시안에 의견 남기기", "시안 보기"),
                ("출시", "변경 사항을 한눈에", "기록 보기"),
            ],
        ),
        (_, false) if saas => (
            "Ship together",
            "From the first idea to release.",
            [
                ("Plan", "Map the next sprint", "Create board"),
                ("Review", "Collect feedback", "Open drafts"),
                ("Ship", "Track changes", "See releases"),
            ],
        ),
        (_, true) if dashboard => (
            "이번 주 실적",
            "지난주와 비교한 예시 데이터입니다.",
            [
                ("방문자", "8,240명 · 12% 증가", "유입 분석"),
                ("주문", "312건 · 4% 증가", "주문 보기"),
                ("반품", "6건 · 2건 감소", "사유 보기"),
            ],
        ),
        (_, false) if dashboard => (
            "Weekly overview",
            "Sample data compared with last week.",
            [
                ("Visitors", "8,240 · up 12%", "View traffic"),
                ("Orders", "312 · up 4%", "View orders"),
                ("Returns", "6 · down 2", "See reasons"),
            ],
        ),
        (_, true) if shop => (
            "책상 위의 도구",
            "매일 손이 가는 문구를 모았습니다.",
            [
                ("무지 노트", "8,000원", "노트 담기"),
                ("황동 자", "12,000원", "자 담기"),
                ("잉크 펜", "6,000원", "펜 담기"),
            ],
        ),
        (_, false) if shop => (
            "Desk essentials",
            "Everyday tools for writing and drawing.",
            [
                ("Notebook", "$8", "Add notebook"),
                ("Brass ruler", "$12", "Add ruler"),
                ("Ink pen", "$6", "Add pen"),
            ],
        ),
        (true, true) => (
            "나에게 맞는 요금제",
            "필요한 만큼 선택하세요.",
            [
                ("개인", "무료", "시작하기"),
                ("프로", "월 12,000원", "프로 선택"),
                ("팀", "월 32,000원", "팀 선택"),
            ],
        ),
        (true, false) => (
            "Choose a plan",
            "Monthly billing. Cancel anytime.",
            [
                ("Personal", "Free", "Get started"),
                ("Pro", "$12 / month", "Choose Pro"),
                ("Team", "$32 / month", "Choose Team"),
            ],
        ),
        (false, true) => (
            "여름 워크숍",
            "수업을 선택하고 자리를 예약하세요.",
            [
                ("활자 포스터", "금요일 오후 2시", "활자 수업 신청"),
                ("종이 제본", "토요일 오전 10시", "제본 수업 신청"),
                ("잉크 드로잉", "일요일 오후 3시", "드로잉 수업 신청"),
            ],
        ),
        (false, false) => (
            "Summer workshops",
            "Choose a session and reserve a seat.",
            [
                ("Letterpress", "Friday, 2 PM", "Book print"),
                ("Bookbinding", "Saturday, 10 AM", "Book binding"),
                ("Ink drawing", "Sunday, 3 PM", "Book drawing"),
            ],
        ),
    };
    let title = parts.get(1).copied().unwrap_or(heading);
    let label = if saas {
        "PRODUCT   /   PLATFORM"
    } else if dashboard {
        "REPORT   /   WEEKLY"
    } else if shop {
        "SHOP   /   STATIONERY"
    } else if pricing {
        "PLANS   /   MONTHLY"
    } else {
        "STUDIO   /   WORKSHOPS"
    };
    Ok(screen(label, title, body, &cards, dark, columns))
}
pub(super) fn screen(
    label: &str,
    title: &str,
    body: &str,
    cards: &[(&str, &str, &str)],
    dark: bool,
    columns: i32,
) -> Value {
    let mut items = vec![
        json!({"id":"label","role":"eyebrow","text":label}),
        json!({"id":"title","role":"heading","text":title}),
        json!({"id":"intro","role":"body","text":body}),
    ];
    for (i, (name, desc, action)) in cards.iter().enumerate() {
        items.push(json!({"id":format!("option{}",i+1),"role":"card","text":name,"description":desc,"action":action,"icon":"→"}));
    }
    let (background, ink, accent) = if dark {
        ("#101f22", "#f5f5ed", "#c2f589")
    } else {
        ("#f8f7f2", "#172521", "#154f42")
    };
    json!({"width":960,"height":480,"react":true,"repair":true,"items":items,
        "variants":[{"background":background,"ink":ink,"accent":accent,"padding":40,"gap":24}],
        "system":{"columns":columns,"heading":48,"cardHeading":24,"font":"system-ui","centerButtons":true,"fitHeight":true}})
}

// Check the PNG header and pixel budget before embedding. The editor decodes the raster.
pub(super) fn pixels(src: &str) -> Result<u64> {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let data = src
        .strip_prefix("data:image/png;base64,")
        .ok_or("expected PNG data URL")?;
    let raw = data.trim_end_matches('=');
    if !data.starts_with("iVBORw0KGgoAAAANSUhEUg")
        || data.len() < 60
        || data.len() % 4 != 0
        || data.len() - raw.len() > 2
        || !raw
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/')
    {
        return Err("invalid PNG data");
    }
    let mut header = 0u128;
    for &c in &data.as_bytes()[20..32] {
        header = header * 64 + TABLE.iter().position(|&x| x == c).unwrap() as u128;
    }
    let (w, h) = ((header >> 32) as u32, header as u32);
    if !(1..=16384).contains(&w) || !(1..=16384).contains(&h) {
        return Err("invalid PNG dimensions");
    }
    Ok(u64::from(w) * u64::from(h))
}

pub(super) fn resolve(mut input: Value) -> Result<Brief> {
    if let Some(library) = input.as_object_mut().and_then(|o| o.remove("library")) {
        let Value::Object(fields) = library else {
            return Err("invalid library");
        };
        if fields.len() != 3
            || !fields.contains_key("components")
            || !fields.contains_key("variants")
            || !fields.contains_key("system")
        {
            return Err("invalid library");
        }
        for (key, value) in fields {
            if input.get(&key).is_some() {
                return Err("conflicting library field");
            }
            input[key] = value;
        }
    }
    let Some(lib) = input.as_object_mut().and_then(|o| o.remove("components")) else {
        return serde_json::from_value(input).map_err(|_| "invalid brief");
    };
    let Value::Object(lib) = lib else {
        return Err("expected components");
    };
    if lib.len() > 64
        || lib.iter().any(|(name, c)| {
            name.is_empty()
                || name.len() > 48
                || name == "__proto__"
                || !name
                    .bytes()
                    .all(|v| v.is_ascii_alphanumeric() || matches!(v, b'_' | b'-'))
                || !matches!(
                    c["role"].as_str(),
                    Some("heading" | "body" | "button" | "card" | "eyebrow")
                )
                || c.as_object()
                    .unwrap()
                    .iter()
                    .any(|(key, v)| match key.as_str() {
                        "role" => false,
                        "text" => !v.as_str().is_some_and(valid_text),
                        "description" | "action" => {
                            c["role"] != "card" || !v.as_str().is_some_and(valid_text)
                        }
                        "icon" => {
                            !matches!(c["role"].as_str(), Some("card" | "button"))
                                || !matches!(v.as_str(), Some("→" | "↗" | "✓" | "＋"))
                        }
                        "indent" => !v.as_u64().is_some_and(|n| n <= 65535),
                        _ => true,
                    })
        })
    {
        return Err("invalid component");
    }
    let mut instances = BTreeMap::new();
    let items = input["items"].as_array_mut().ok_or("expected items")?;
    if items.len() > 64 {
        return Err("too many instances");
    }
    for (index, item) in items.iter_mut().enumerate() {
        if item.get("use").is_some() {
            instances.insert(index, item.clone());
        }
        let obj = item.as_object_mut().ok_or("expected item")?;
        if let Some(name) = obj.remove("use") {
            let base = lib
                .get(name.as_str().ok_or("expected component name")?)
                .ok_or("unknown component")?;
            if obj.contains_key("role") {
                return Err("cannot override role");
            }
            for (key, value) in base.as_object().unwrap() {
                obj.entry(key).or_insert_with(|| value.clone());
            }
        }
    }
    input["components"] = Value::Object(lib);
    let mut b: Brief = serde_json::from_value(input).map_err(|_| "invalid brief")?;
    b.instances = instances;
    Ok(b)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CopyDraft {
    label: String,
    title: String,
    intro: String,
    dark: bool,
    columns: i32,
    cards: [Card; 3],
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Card {
    pub(super) name: String,
    pub(super) description: String,
    pub(super) action: String,
}

fn decode(reply: &[u8]) -> Result<Value> {
    let response: Value = serde_json::from_slice(reply).map_err(|_| "invalid Ollama response")?;
    if response["done"] != true || response["done_reason"] == "length" {
        return Err("incomplete model response");
    }
    let draft: CopyDraft =
        serde_json::from_str(response["response"].as_str().ok_or("missing draft")?)
            .map_err(|_| "invalid model draft")?;
    Ok(from_copy(draft))
}

pub(super) fn custom(mut copy: Value, dark: bool, columns: i32) -> Result<Value> {
    if !copy.is_object()
        || copy.get("dark").is_some()
        || copy.get("columns").is_some()
        || !copy["cards"]
            .as_array()
            .is_some_and(|cards| cards.iter().all(Value::is_object))
    {
        return Err("expected screen copy and three cards");
    }
    copy["dark"] = json!(dark);
    copy["columns"] = json!(columns);
    let draft = serde_json::from_value(copy).map_err(|_| "invalid screen copy")?;
    Ok(from_copy(draft))
}

fn from_copy(draft: CopyDraft) -> Value {
    let cards = draft
        .cards
        .each_ref()
        .map(|c| (c.name.as_str(), c.description.as_str(), c.action.as_str()));
    let mut brief = screen(
        &draft.label,
        &draft.title,
        &draft.intro,
        &cards,
        draft.dark,
        draft.columns,
    );
    brief["optimize"] = json!(true);
    brief
}

pub(crate) fn compose(input: Value) -> Result<Value> {
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    let prompt = input["prompt"]
        .as_str()
        .filter(|s| {
            !s.trim().is_empty()
                && s.len() <= 1024
                && !s.chars().any(char::is_control)
                && input.as_object().is_some_and(|o| o.len() == 1)
        })
        .ok_or("expected a single short prompt")?;
    let string = json!({"type":"string"});
    let card = json!({"type":"object","properties":{"name":string,"description":string,"action":string},"required":["name","description","action"]});
    let format = json!({"type":"object","properties":{"title":string,"label":string,"intro":string,"dark":{"type":"boolean"},"columns":{"type":"integer","enum":[1,2,3]},"cards":{"type":"array","minItems":3,"maxItems":3,"items":card}},"required":["title","label","intro","dark","columns","cards"]});
    let request = json!({"model":"qwen3.5:4b","prompt":prompt,"system":"Write concise screen copy in the user's language. Use a short category label, title, one sentence intro and exactly three distinct cards with short action verbs. No line breaks. Choose dark mode and 1 to 3 columns.","format":format,"stream":false,"think":false,"options":{"temperature":0,"num_predict":768},"keep_alive":0});
    let mut child = Command::new("curl")
        .args([
            "-q",
            "-fs",
            "--noproxy",
            "*",
            "--max-time",
            "90",
            "--max-filesize",
            "65536",
            "-H",
            "Content-Type: application/json",
            "--data-binary",
            "@-",
            "http://127.0.0.1:11434/api/generate",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "curl required")?;
    let sent = child
        .stdin
        .take()
        .unwrap()
        .write_all(request.to_string().as_bytes());
    let output = child.wait_with_output().map_err(|_| "local model failed")?;
    if sent.is_err() || !output.status.success() {
        return Err("check local Ollama and qwen3.5:4b");
    }
    decode(&output.stdout)
}

#[test]
fn model_output_is_data_only() {
    let card = json!({"name":"<script>","description":"Details","action":"Go"});
    let draft = json!({"label":"Books","title":"Today","intro":"New","columns":3,"dark":false,"cards":[card,card,card]});
    let reply = |d: Value| json!({"done":true,"response":d.to_string()}).to_string();
    let b = decode(reply(draft).as_bytes()).unwrap();
    assert!(
        compile(b).unwrap()["html"]
            .as_str()
            .unwrap()
            .contains("&lt;script&gt;")
    );
    for bad in [
        "bad",
        "{}",
        r#"{"done":true}"#,
        &reply(json!({"command":"run"})),
    ] {
        assert!(decode(bad.as_bytes()).is_err())
    }
}
