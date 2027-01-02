use super::html::read;
use super::tests_drawio::{accepted, all};
use serde_json::{Value, json};

fn named<'a>(layers: &[&'a Value], name: &str) -> &'a Value {
    layers.iter().copied().find(|l| l["name"] == name).unwrap_or_else(|| panic!("no layer {name}: {layers:?}"))
}

#[test]
fn a_short_or_landscape_query_does_not_match_a_tall_window() {
    let d = read("<style>#box{height:50vh;width:50vw} @media (max-height:850px){#box{width:8px}}
        @media (orientation:landscape){#box{height:9px}}</style><div id=box></div>", 390.0).unwrap();
    let layers = all(&d.pages[0].1);
    let item = named(&layers, "box");
    assert_eq!(item["width"].as_f64(), Some(195.0));
    assert_eq!(item["height"].as_f64(), Some(450.0));
}

#[test]
fn selectors_inheritance_variables_calc_and_media() {
    let d = read("<title>T</title><style>:root{--c:#f00;--w:100px} div p{color:blue} #a{color:var(--c)} p.x{color:green}
        .box{width:calc(var(--w) * 2 + 10px);color:var(--none, rgb(0 128 0))} @media (max-width:500px){.box{width:1px}}
        li:nth-child(2):not(.y){color:red!important} li.y,ol li{color:blue} h1::before{content:'> '} h2::after{content:\"é}</style>
        <h1>Hi</h1><div><p id=a class=x>one</p></div><div class=box>two</div><ol><li>a<li>b</ol>", 800.0).unwrap();
    let layers = all(&d.pages[0].1);
    assert_eq!(d.pages[0].0, "T");
    assert_eq!(named(&layers, "one")["fills"], json!(["#FF0000FF"]));
    assert_eq!((named(&layers, "two")["width"].as_f64(), &named(&layers, "two")["fills"]), (Some(210.0), &json!(["#008000FF"])));
    assert_eq!(named(&layers, "2. b")["fills"], json!(["#FF0000FF"]));
    assert_eq!(named(&layers, "> Hi")["fontSize"], 32.0);
    accepted(d);
}

#[test]
fn flex_card_centered_container_and_collapsed_margins() {
    let d = read("<style>body{margin:0}.wrap{max-width:600px;margin:0 auto}.card{display:flex;gap:12px;justify-content:space-between;padding:16px;
        background:linear-gradient(90deg,#000,#fff 80%);box-shadow:0 2px 4px rgba(0,0,0,.2), inset 0 0 1px red;border-radius:8px}
        .grow{flex:1}p{margin:10px 0}p.big{margin-top:30px}</style>
        <div class=wrap><div class=card><span class=grow>L</span><button>Go</button></div><p>a</p><p class=big>b</p><p>c</p></div>", 1000.0).unwrap();
    let layers = all(&d.pages[0].1);
    let card = named(&layers, "card");
    assert_eq!((&card["layoutMode"], &card["itemSpacing"], &card["primaryAxisAlignItems"]), (&json!("HORIZONTAL"), &json!(12.0), &json!("SPACE_BETWEEN")));
    assert_eq!((&card["fills"][0]["type"], &card["effects"][1]["type"]), (&json!("GRADIENT_LINEAR"), &json!("INNER_SHADOW")));
    let wrap = named(&layers, "wrap");
    assert_eq!((&wrap["maxWidth"], &wrap["itemSpacing"]), (&json!(600.0), &json!(10.0)));
    assert!(layers.iter().any(|l| l["name"] == "Space" && l["counterAxisAlignItems"] == "CENTER"));
    assert!(layers.iter().any(|l| l["name"] == "Space" && l["padding"] == json!([20.0, 0.0, 0.0, 0.0])));
    accepted(d);
}

#[test]
fn mixed_words_table_list_fields_and_grid() {
    let d = read("<p>a <b>bold</b>\n  <a href='https://example.com'>link</a> &amp; &#x41;</p><table><tr><td>1<td>2</tr></table>
        <ul><li>item</ul><input placeholder=Name><input type=checkbox checked><select><option>x<option selected>y</select><textarea>t</textarea>
        <hr><progress value=.5></progress><div style='display:grid;grid-template-columns:repeat(3,1fr);gap:8px'><div style='grid-column:span 2'>g</div><div>h</div></div>", 800.0).unwrap();
    let layers = all(&d.pages[0].1);
    let words = named(&layers, "a bold link & A");
    assert_eq!(words["styledRanges"][0], json!({"fontWeight": 700, "start": 2, "end": 6}));
    for name in ["• item", "Name", "y", "t", "hr", "progress", "checkbox"] {
        named(&layers, name);
    }
    assert!(layers.iter().any(|l| l["layoutMode"] == "GRID" && l["gridColumns"].as_array().is_some_and(|c| c.len() == 3)));
    accepted(d);
}

#[test]
fn absolute_svg_pictures_and_what_is_left_out() {
    let png = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
    let html = format!("<div style='position:relative;height:100px;clip-path:circle(5px)'><i style='position:absolute;top:50%;left:4px;transform:translate(-50%,-50%)'>x</i></div>
        <svg width=20 height=10><path d='M0 0'/></svg><img src='{png}' width=40><img src='https://example.com/a.png'><script>alert('<p>')</script>");
    let d = read(&html, 800.0).unwrap();
    let layers = all(&d.pages[0].1);
    let x = named(&layers, "x");
    assert_eq!((&x["inset"], &x["shift"]), (&json!([{"share": 0.5}, null, null, 4.0]), &json!([-0.5, -0.5])));
    assert_eq!(named(&layers, "svg")["svg"], "<svg width=20 height=10><path d='M0 0'/></svg>");
    assert_eq!(d.pictures.len(), 1);
    assert!(d.skipped.iter().any(|s| s.0 == "css property clip-path"));
    assert!(layers.iter().all(|l| l["characters"].as_str().is_none_or(|c| !c.contains("alert"))));
}

#[test]
fn children_of_a_grid_get_their_cells() {
    let d = read("<style>body{margin:0}.g{display:grid;grid-template-columns:100px 1fr 2fr;column-gap:10px;width:420px}</style><div class=g>
        <div id=a style='grid-column:2 / span 2'></div><div id=b></div><div id=c style='grid-column:-2 / -1;grid-row:1 / 3'></div><div id=d style='place-self:center;align-self:end;justify-self:center'>x</div></div>
        <div style='display:grid;grid-template-areas:\"top top\" \"side main\"'><i id=main style='grid-area:main'></i><i id=top style='grid-area:top'></i></div>", 800.0).unwrap();
    let layers = all(&d.pages[0].1);
    let cell = |name: &str| ["gridColumn", "gridRow", "gridColumnSpan", "gridRowSpan"].map(|k| named(&layers, name)[k].as_u64().unwrap_or(99));
    // Browsers give those with a row their cells first, and never go back to a free one.
    assert_eq!([cell("a"), cell("b"), cell("c"), cell("x")], [[1, 2, 2, 1], [0, 3, 1, 1], [2, 0, 1, 2], [1, 3, 1, 1]]);
    assert_eq!([cell("main"), cell("top")], [[1, 1, 1, 1], [0, 0, 2, 1]]);
    assert_eq!((&named(&layers, "x")["maxWidth"], &named(&layers, "x")["gridChildVerticalAlign"]), (&json!(100.0), &json!("MAX")));
    accepted(d);
}

#[test]
fn margins_that_take_what_is_left_push_a_child_to_the_end() {
    let d = read("<div style='display:flex;flex-direction:column;height:300px'><p id=a>a</p><p style='margin:auto 0 0'>b</p></div>
        <div style='display:flex'><b>c</b><b style='margin-left:auto'>d</b></div>", 800.0).unwrap();
    let layers = all(&d.pages[0].1);
    let around = |name: &str| layers.iter().copied().find(|l| l["name"] == "Space" && l["children"][0]["name"] == name).unwrap();
    assert_eq!((&around("b")["primaryAxisAlignItems"], &around("b")["layoutSizingVertical"]), (&json!("MAX"), &json!("FILL")));
    assert_eq!((&around("d")["counterAxisAlignItems"], &around("d")["layoutSizingHorizontal"]), (&json!("MAX"), &json!("FILL")));
    accepted(d);
}

#[test]
fn broken_and_damaged_input_never_panics() {
    assert!(read("just words", 800.0).is_err());
    accepted(read("<div><p>one<p>two</span></div></div><ul><li a='<b", 800.0).unwrap());
    let base = "<style>a>b~c{margin:calc(1px + var(--x,2em))}@media (min-width:1px){.a::after{content:'x'}}</style><div class=a style='flex:1 1;font:12px/1.5 x;width:50%'><table><td>&#9999999;<svg/><input></div>";
    let mut seed = 1u64;
    let mut next = |n: usize| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (seed >> 33) as usize % n
    };
    let pool: Vec<char> = "<>/=\"'{}()[]:;,.#%!&*+~-@ anp0é9".chars().collect();
    for _ in 0..2000 {
        let mut text: Vec<char> = base.chars().collect();
        for _ in 0..1 + next(8) {
            let at = next(text.len());
            match next(3) {
                0 => text[at] = pool[next(pool.len())],
                1 => text.insert(at, pool[next(pool.len())]),
                _ => _ = text.remove(at),
            }
        }
        let _ = read(&text.iter().collect::<String>(), 800.0);
    }
    let deep = "<div>".repeat(5000);
    assert!(read(&deep, 800.0).is_ok());
}

#[test]
fn names_with_escaped_letters_and_sheets_for_some_media() {
    let d = read("<style>.md\\:w-1\\/2{width:120px} #\\31 a{width:80px} @media (min-width:600px){.lg\\:w-\\[40px\\]{width:40px}}</style>
        <style media=print>div{width:1px!important}</style><link rel=stylesheet href=https://a.test/b.css><link rel=preload href=c.css>
        <div id=one class='md:w-1/2'></div><div id=1a aria-label=two></div><div id=three class='lg:w-[40px]'></div>", 800.0).unwrap();
    let layers = all(&d.pages[0].1);
    assert_eq!(["one", "two", "three"].map(|name| named(&layers, name)["width"].as_f64()), [Some(120.0), Some(80.0), Some(40.0)]);
    assert_eq!(d.skipped, [("style sheet in another file".to_owned(), 1)]);
}

#[test]
fn a_saved_page_has_its_sheets_and_pictures() {
    let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
    let part = |kind: &str, url: &str, way: &str, body: &str| format!("--b\r\nContent-Type: {kind}\r\nContent-Transfer-Encoding: {way}\r\nContent-Location: {url}\r\n\r\n{body}\r\n");
    let page = "<title>Saved</title><link rel=3D\"stylesheet\" href=3D\"cid:css-1@mhtml.blink\"><link rel=3Dstylesheet href=3D/all.css><div id=3Dhero><img src=3Da.png id=3Dx alt=3Dphoto><img src=3Dlogo.svg alt=3Dlogo height=3D10><img src=3Db.avif alt=3Dother></div>";
    let text = ["Snapshot-Content-Location: https://a.test/shop/?q=1#top\r\nMIME-Version: 1.0\r\nContent-Type: multipart/related; boundary=\"b\"\r\n\r\n".to_owned(),
        part("text/html", "https://a.test/shop/", "quoted-printable", page), part("text/css", "cid:css-1@mhtml.blink", "7bit", "img{width:30px}"),
        part("text/css", "https://a.test/all.css", "7bit", "#hero{width:200px;height:100px;background:#fff url(i/a.png)}"), part("image/png", "https://a.test/shop/a.png", "base64", png),
        part("image/png", "https://a.test/i/a.png", "base64", png), part("image/svg+xml", "https://a.test/shop/logo.svg", "7bit", "<svg viewBox='0 0 40 20'><path d='M0 0h40v20z'/></svg>"),
        part("image/avif", "https://a.test/shop/b.avif", "base64", "AAAA"), "--b--\r\n".into()].concat();
    let d = read(&text, 800.0).unwrap();
    let layers = all(&d.pages[0].1);
    assert_eq!(d.pages[0].1[0]["webPage"], json!({"url": "https://a.test/shop/", "viewport": {"width": 800, "height": 900}}));
    let (hero, photo, logo) = (named(&layers, "hero"), named(&layers, "photo"), named(&layers, "logo"));
    assert_eq!((&hero["fills"][1]["type"], hero["width"].as_f64(), &photo["fills"][0]["type"], photo["width"].as_f64()), (&json!("IMAGE"), Some(200.0), &json!("IMAGE"), Some(30.0)));
    assert_eq!((&logo["type"], logo["width"].as_f64(), logo["height"].as_f64()), (&json!("SVG"), Some(30.0), Some(10.0)));
    assert_eq!((d.pictures.len(), d.skipped.clone()), (2, vec![("picture of the kind avif".to_owned(), 1)]));
    accepted(d);
}

#[test]
fn inline_names_and_buttons_of_forms() {
    let d = read("<p>Call <tt>free()</tt> on <dfn>it</dfn></p><p>so <math><mi>N</mi><mo>=</mo><mn>2</mn><annotation>tex</annotation></math> now</p><ul><li><p>in a <b>block</b></p></li><li>not</li></ul><form><input type=submit value=Go><input type=text value=Go2></form>", 800.0).unwrap();
    let layers = all(&d.pages[0].1);
    for words in ["Call free() on it", "so N=2 now", "• in a block", "• not"] {
        named(&layers, words);
    }
    let fields: Vec<&&Value> = layers.iter().filter(|l| l["name"] == "input").collect();
    assert_eq!((&fields[0]["layoutSizingHorizontal"], &fields[1]["layoutSizingHorizontal"]), (&json!("HUG"), &json!("FIXED")));
    accepted(d);
}

#[test]
fn only_a_link_with_an_address_is_blue() {
    let d = read("<style>.nav a{color:inherit}</style><p><a>plain</a></p><p><a href=x>far</a></p><div class=nav><p><a href=x>own</a></p></div>", 800.0).unwrap();
    let layers = all(&d.pages[0].1);
    let blue = json!(["#0000EEFF"]);
    assert_eq!(["plain", "far", "own"].map(|name| named(&layers, name)["styledRanges"][0]["fills"] == blue), [false, true, false]);
}

#[test]
fn pictures_behind_elements_have_their_size_and_never_hide_the_color() {
    let svg = "url(\"data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='32' height='16'%3E%3Crect width='32' height='16' fill='red'/%3E%3C/svg%3E\")";
    let page = format!("<style>div{{width:300px;height:100px;background-color:#123456;background-image:{svg}}} #cover{{background-size:cover}} #fit{{background-size:contain}}
        #wide{{background-size:100% 100%}} #half{{background-size:16px}} #icon{{background-repeat:no-repeat}} #moved{{background-position:-20px 0}}
        #gone{{background-image:url(no.png)}} #bare{{background:url(no.png)}} #short{{background:{svg} center/auto 8px #fff}} #two{{background-image:{svg},linear-gradient(red,blue);background-size:cover}}</style>
        <div id=cover></div><div id=fit></div><div id=wide></div><div id=tiles></div><div id=half></div><div id=icon></div><div id=moved></div><div id=gone></div><div id=bare></div><div id=short></div><div id=two></div>");
    let d = read(&page, 800.0).unwrap();
    let layers = all(&d.pages[0].1);
    let fills = |name: &str| named(&layers, name)["fills"].as_array().unwrap().clone();
    assert_eq!(["cover", "fit", "wide", "tiles"].map(|name| fills(name)[1]["scaleMode"].clone()), ["FILL", "FIT", "CROP", "TILE"]);
    // Four pixels are drawn to a unit.
    assert_eq!(["tiles", "half", "short"].map(|name| fills(name)[1]["scale"].as_f64()), [Some(0.25), Some(0.125), Some(0.125)]);
    assert_eq!(["icon", "moved", "gone"].map(fills), [(); 3].map(|()| vec![json!("#123456FF")]));
    assert_eq!((fills("bare"), fills("short")[0].clone()), (vec![json!("#CCCCCCFF")], json!("#FFFFFFFF")));
    assert_eq!((&fills("two")[1]["type"], &fills("two")[2]["scaleMode"]), (&json!("GRADIENT_LINEAR"), &json!("FILL")));
    let size = image::load_from_memory(&d.pictures[0].1).unwrap();
    assert_eq!((d.pictures.len(), size.width(), size.height()), (1, 128, 64));
    assert_eq!(d.skipped, [("background picture in one place".to_owned(), 2), ("picture that is not a data URL".to_owned(), 2)]);
    accepted(d);
}

#[test]
fn a_narrow_body_is_placed_by_its_margins() {
    for (style, padding) in [("margin:0 auto;max-width:320px", [0, 240, 0, 240]), ("margin:10px;width:400px;padding:5px", [15, 385, 15, 15]), ("margin:0 0 0 auto;width:50%", [0, 0, 0, 400]), ("margin:0 auto;max-width:900px", [0; 4])] {
        let d = read(&format!("<body style='{style}'><div id=box style='height:9px'></div></body>"), 800.0).unwrap();
        let root = &d.pages[0].1[0];
        assert_eq!((root["width"].as_f64(), root["padding"].as_array().unwrap().iter().map(|p| p.as_f64().unwrap() as i32).collect::<Vec<_>>()), (Some(800.0), padding.to_vec()), "{style}");
        accepted(d);
    }
}
