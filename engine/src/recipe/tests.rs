use super::*;

fn shader(code: &str) -> Result<Shader, String> {
    Shader::from_json(&json!({"code": code}))
}

/// The color in the middle of a layer of 100 by 100.
fn middle(code: &str) -> [u8; 4] {
    let made = shader(code).unwrap_or_else(|e| panic!("{e}\n{code}"));
    let out = made.draw([100.0; 2], 101, 101);
    out[(50 * 101 + 50) * 4..][..4].try_into().unwrap()
}

/// The value of an expression, which has to be between 0 and 1.
fn worth(body: &str) -> f32 {
    f32::from(middle(&format!("half4 main(float2 p) {{ {body} }}"))[0]) / 255.0
}

#[test]
fn shader_code_works_out_values() {
    for (code, value) in [
        ("float a = 0.1, b = 0.2; return half4(a + b * 2.0);", 0.5),
        ("return half4(1.0 - 0.25 - 0.25);", 0.5),
        ("return half4(p.x / 100.0);", 0.5),
        ("float2 q = p / size; return half4(q.yx.x * q.x, 0, 0, 1);", 0.25),
        ("int n = 7 / 2; return half4(float(n) / 10.0);", 0.3),
        ("return half4(mod(-0.25, 1.0));", 0.75),
        ("return half4(fract(3.25) + clamp(9.0, 0.0, 0.25));", 0.5),
        ("return half4(mix(0.2, 0.6, 0.5));", 0.4),
        ("return half4(smoothstep(0.0, 100.0, p.x));", 0.5),
        ("return half4(length(float2(0.3, 0.4)));", 0.5),
        ("return half4(dot(float2(0.5, 0.2), float2(1, 1)));", 0.7),
        ("return half4(step(0.5, 0.4) + 0.2);", 0.2),
        ("return half4(p.x > 40.0 && !(p.y < 40.0) ? 0.8 : 0.1);", 0.8),
        ("float v = 0.0; if (p.x > 60.0) { v = 1.0; } else if (p.x > 40.0) v = 0.6; else { v = 0.1; } return half4(v);", 0.6),
        ("float v = 0.0; for (int i = 0; i < 4; i++) { v += 0.1; } return half4(v);", 0.4),
        ("float v = 0.0; for (int i = 0; i < 9; i++) { if (i == 3) continue; if (i > 5) break; v += 0.1; } return half4(v);", 0.5),
        ("float v = 0.0; for (int i = 0; i < 100; i++) { if (float(i) * 10.0 > p.x) break; v += 0.1; } return half4(v);", 0.6),
        ("float2 q = float2(1, 0) * 0.5; q.y = q.x; q *= 0.5; return half4(q.x + q.y);", 0.5),
        ("float2x2 m = float2x2(0, 1, -1, 0); float2 q = m * float2(0.5, 0); return half4(q.y);", 0.5),
        ("float2x2 m = float2x2(0, 1, -1, 0); return half4((m * m)[0].x + 1.3);", 0.3),
        ("float3 c = cross(float3(1, 0, 0), float3(0, 1, 0)); return half4(c.z * 0.4);", 0.4),
        ("if (p.x > 40.0) return half4(0.3); return half4(0.9);", 0.3),
        ("float a[2]; return half4(1);", -1.0),
    ] {
        if value < 0.0 {
            assert!(shader(&format!("half4 main(float2 p) {{ {code} }}")).is_err());
            continue;
        }
        let code = format!("uniform float2 size; half4 main(float2 p) {{ {code} }}");
        let got = f32::from(middle(&code)[0]) / 255.0;
        assert!((got - value).abs() < 0.012, "{got} instead of {value}: {code}");
    }
    assert!((worth("return half4(atan(1.0, 1.0));") - 0.785).abs() < 0.01);
}

#[test]
fn functions_constants_and_uniforms_are_known() {
    let code = "
        // Bands of two colors.
        uniform float count = 4;
        uniform half4 tint = half4(1, 0, 0, 1); /* a comment */
        uniform float2 size;
        const float HALF = 0.5;
        float band(float v) { return step(HALF, fract(v)); }
        void shift(inout float2 q, float by) { q.x += by; }
        half4 main(float2 p) {
            float2 q = p / size;
            shift(q, 0.125);
            return mix(half4(0, 0, 1, 1), tint, band(q.x * count));
        }";
    let made = shader(code).unwrap();
    let list = made.uniforms();
    assert_eq!(list[0], json!({"name": "count", "type": "NUMBER", "count": 1, "value": 4}));
    assert_eq!((&list[1]["type"], &list[1]["value"], list.len()), (&json!("COLOR"), &json!("#FF0000"), 2));
    let column = |s: &Shader, x: usize| s.draw([80.0, 10.0], 80, 10)[x * 4..][..4].to_vec();
    assert_eq!((column(&made, 2), column(&made, 12)), (vec![255, 0, 0, 255], vec![0, 0, 255, 255]));
    let other = Shader::from_json(&json!({"code": code, "values": {"tint": "#00FF0080", "gone": 1, "count": 1}})).unwrap();
    assert_eq!((column(&other, 2), column(&other, 40)), (vec![0, 0, 255, 255], vec![0, 255, 0, 128]));
    assert!(Shader::from_json(&json!({"code": code, "values": {"count": "many"}})).unwrap_err().contains("count"));
    // Code from sites that show shaders counts from the bottom.
    let toy = "void mainImage(out vec4 fragColor, in vec2 fragCoord) { vec2 uv = fragCoord / iResolution.xy; fragColor = vec4(uv.y, 0.5 + 0.5 * cos(iTime), 0.0, 0.0); }";
    let out = shader(toy).unwrap().draw([10.0; 2], 10, 10);
    assert_eq!(out[..4], [242, 255, 0, 255]);
}

#[test]
fn wrong_code_says_where_and_why() {
    let wrap = |body: &str| format!("half4 main(float2 p) {{\n{body}\n}}");
    for (code, says) in [
        (String::new(), "needs a function"),
        (wrap("return half4(q);"), "line 2: “q” is not known"),
        (wrap("float a = 1.0"), "“;” is expected, not “}”"),
        (wrap("return half4(1, 2);"), "4 parts are needed"),
        (wrap("return float2(1);"), "another type"),
        (wrap("while (true) {}"), "“for” or “if” is expected"),
        (wrap("float v = 0.0; for (int i = 0; float(i) < p.x; i++) v += 1.0; return half4(v);"), "cannot depend on the pixel"),
        (wrap("float v = 0.0; for (int i = 0; i < 9; i += 0) v += 1.0; return half4(v);"), "too long"),
        (wrap("return half4(noise(p));"), "no function “noise”"),
        (wrap("return half4(1) §;"), "“§” has no meaning"),
        ("float f(float a) { return f(a); } half4 main(float2 p) { return half4(f(1.0)); }".into(), "calls itself"),
        ("uniform float a; half4 main(float2 p) { a = 1.0; return half4(a); }".into(), "cannot be changed"),
        (wrap(&format!("return half4({}1.0{});", "(".repeat(50), ")".repeat(50))), "too deeply"),
        (wrap(&format!("return half4({}1.0);", "1.0 + ".repeat(500))), "too long"),
    ] {
        let error = shader(&code).map(|_| ()).unwrap_err();
        assert!(error.contains(says), "{error} instead of {says}");
    }
    // Whatever is cut off or changed, there is an answer.
    let code = wrap("float2 q = p * 0.1; for (int i = 0; i < 3; i++) { q = float2x2(1, 2, 3, 4) * q.yx; if (q.x > 1.0) { break; } } return half4(q, 0, 1);");
    let mut seed = 7_u32;
    for i in 0..3000 {
        let mut bytes = code.clone().into_bytes();
        for _ in 0..1 + i % 3 {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let at = seed as usize % bytes.len();
            bytes[at] = b" (){}[];=+-*/<>.,x1i"[(seed >> 16) as usize % 20];
        }
        let _ = shader(&String::from_utf8_lossy(&bytes));
        let _ = shader(&code[..i % code.len()]);
    }
}

fn plain_mesh() -> Mesh {
    let colors = ["#FF0000", "#00FF00", "#0000FF", "#FFFFFF"];
    Mesh::from_json(&json!({"columns": 2, "rows": 2, "points": colors.map(|c| json!({"color": c}))})).unwrap()
}

#[test]
fn a_mesh_blends_the_colors_of_its_points() {
    let mesh = plain_mesh();
    let out = mesh.draw(101, 101);
    let at = |out: &[u8], x: usize, y: usize| -> [u8; 4] { out[(y * 101 + x) * 4..][..4].try_into().unwrap() };
    assert!(out.as_chunks::<4>().0.iter().all(|p| p[3] == 255), "no gaps");
    assert_eq!(at(&out, 50, 50), [128, 128, 128, 255]);
    assert!(at(&out, 0, 0)[0] > 253 && at(&out, 100, 0)[1] > 253 && at(&out, 0, 100)[2] > 253);

    // A bigger grid with a point that was moved, and one whose side is bent.
    let points: Vec<Value> = (0..9).map(|i| if i == 4 { json!({"color": "#000000", "at": [0.25, 0.75]}) } else { json!({"color": "#FFFFFF"}) }).collect();
    let mut mesh = Mesh::from_json(&json!({"columns": 3, "rows": 3, "points": points})).unwrap();
    let out = mesh.draw(101, 101);
    assert!(at(&out, 25, 75)[0] < 4 && at(&out, 75, 25)[0] > 200);
    assert!(out.as_chunks::<4>().0.iter().all(|p| p[3] == 255), "no gaps");
    mesh.knots[0].handles[1] = Some(Vec2::new(0.1, 0.4));
    assert_eq!(at(&mesh.draw(101, 101), 20, 2)[3], 0, "the upper side is bent down");
    let read = Recipe::from_json(&Recipe::Mesh(mesh.clone()).to_json()).unwrap();
    assert!(matches!(&read, Recipe::Mesh(m) if m.knots[0].handles == mesh.knots[0].handles && m.knots.len() == 9), "{read:?}");
    for wrong in [json!({}), json!({"mesh": {"columns": 1, "rows": 2, "points": []}}), json!({"mesh": {"columns": 2, "rows": 2, "points": [1]}}), json!({"mesh": {}, "shader": {}})] {
        assert!(Recipe::from_json(&wrong).is_err(), "{wrong}");
    }
}

#[test]
fn the_picture_carries_its_recipe() {
    let recipe = Recipe::Mesh(plain_mesh());
    let png = recipe.picture([400.0, 200.0], false).unwrap();
    assert!(recipe.picture([400.0, 200.0], true).unwrap().len() * 9 < png.len());
    assert_eq!(crate::render::dimensions(&png), Some([512, 256]));
    let plain = image::load_from_memory(&png).unwrap().into_rgba8();
    assert_eq!(plain.get_pixel(256, 128).0, [128, 128, 128, 255]);
    assert_eq!(*Recipe::of(&png).unwrap(), recipe);
    assert!(Recipe::of(&png[..60]).is_none() && Recipe::of(b"GIF89a").is_none());
    let bare = crate::export::raster::encode_png(&plain, &Default::default()).unwrap();
    assert!(Recipe::of(&bare).is_none());
}
use kurbo::Vec2;
