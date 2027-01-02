use super::html::read;
use super::html::tailwind::{declarations, parse};
use super::tests_drawio::{accepted, all};
use serde_json::{Value, json};

fn one(class: &str) -> String {
    declarations(class, 800.0).unwrap_or_default().iter().map(|(k, v)| format!("{k}:{v}")).collect::<Vec<_>>().join(";")
}

fn named<'a>(layers: &[&'a Value], name: &str) -> &'a Value {
    layers.iter().copied().find(|l| l["name"] == name).unwrap_or_else(|| panic!("no layer {name}: {layers:?}"))
}

#[test]
fn classes_become_declarations() {
    for (class, css) in [
        ("p-4", "padding:16px"), ("px-2.5", "padding-left:10px;padding-right:10px"), ("-mt-2", "margin-top:-8px"), ("mx-auto", "margin-left:auto;margin-right:auto"),
        ("w-1/2", "width:50%"), ("max-w-7xl", "max-width:1280px"), ("h-screen", "height:100vh"), ("grid-cols-[1fr_2fr]", "grid-template-columns:1fr 2fr"),
        ("col-span-2", "grid-column:span 2"), ("text-sm", "font-size:14px;line-height:20px"), ("text-[13px]", "font-size:13px"), ("bg-[#0af]", "background-color:#0af"),
        ("text-slate-900", "color:#0f172a"), ("bg-black/50", "background-color:rgba(0, 0, 0, 0.5)"), ("w-[calc(100%-2rem)]", "width:calc(100% - 2rem)"),
        ("w-[calc(100%-var(--side-4)*2)]", "width:calc(100% - var(--side-4) * 2)"),
        ("bg-(--my-color)", "background-color:var(--my-color)"), ("[mask-type:luminance]", "mask-type:luminance"), ("rounded-t-lg", "border-top-left-radius:8px;border-top-right-radius:8px"),
        ("border-2", "border-width:2px"), ("font-semibold", "font-weight:600"), ("!hidden", "display:none !important"), ("justify-between", "justify-content:space-between"),
    ] {
        assert_eq!(one(class), css, "{class}");
    }
    assert!(declarations("card", 800.0).is_none() && declarations("hover:p-4", 800.0).is_none() && declarations("dark:p-4", 800.0).is_none());
    assert!(declarations("md:p-4", 700.0).is_none() && declarations("md:p-4", 800.0).is_some() && declarations("max-md:p-4", 800.0).is_none());
    assert!(parse("md:p-4", 800.0).unwrap().rank > parse("pl-1", 800.0).unwrap().rank);
}

#[test]
fn damaged_names_do_not_panic() {
    let pieces = ["p", "bg", "text", "-", "[", "]", "(", ")", "/", ":", "!", "_", "#", "é", "1", "99999999", "md", "rounded", "border", "w", "url("];
    let mut seed = 7u64;
    for _ in 0..2000 {
        let class: String = (0..1 + seed % 9).map(|_| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            pieces[(seed >> 33) as usize % pieces.len()]
        }).collect();
        declarations(&class, 800.0);
    }
}

#[test]
fn a_pricing_card_is_read_with_priority_and_preflight() {
    let d = read("<script src='https://cdn.tailwindcss.com'></script><style>.own{color:#ff0000}</style><body class='w-full'>
        <div id=card class='flex flex-col pl-1 p-4 px-2 space-y-3 rounded-xl bg-slate-900 text-white md:p-8'>
        <h2 class='text-2xl font-bold'>Pro</h2><p class='own text-green-500'>cheap</p><p>last</p></div>", 700.0).unwrap();
    let layers = all(&d.pages[0].1);
    let card = named(&layers, "card");
    assert_eq!(card["padding"], json!([16.0, 8.0, 16.0, 4.0]), "{card}");
    assert_eq!((&card["itemSpacing"], &card["cornerRadius"][0], &card["fills"]), (&json!(12.0), &json!(12.0), &json!(["#0F172AFF"])), "{card}");
    assert_eq!(named(&layers, "Pro")["fontSize"], 24.0);
    assert_eq!(named(&layers, "cheap")["fills"], json!(["#FF0000FF"]));
    accepted(d);
}

#[test]
fn it_is_turned_on_only_for_tailwind_pages() {
    let size = |html: &str| named(&all(&read(html, 800.0).unwrap().pages[0].1), "a")["fontSize"].as_f64();
    assert_eq!(size("<h1>a</h1>"), Some(32.0));
    assert_eq!(size("<link href=/tailwindcss.css><h1>a</h1>"), Some(16.0));
    assert_eq!(size("<style>@tailwind base;</style><h1>a</h1>"), Some(16.0));
    assert_eq!(size("<h1 class='p-1 m-1 flex gap-2 w-4 h-4 text-center font-bold'>a</h1>"), Some(16.0));
    assert_eq!(size("<h1 class='p-1 m-1'>a</h1>"), Some(32.0));
}
