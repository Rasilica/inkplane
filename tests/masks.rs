use inkplane::Editor;
use serde_json::json;

#[test]
fn mask_two_assets_in_one_edit() {
    let mut editor = Editor::default();
    let layers:Vec<_>=(1..=2).map(|id|json!({"kind":"image","x":id*40,"y":5,"w":40,"h":40,"color":"#000000","image":{"id":id,"zoom":100,"fx":50,"fy":50}})).collect();
    editor.apply(&json!({"open":{"version":1,"width":150,"height":50,"background":"#ffffff","layers":layers}}).to_string()).unwrap();
    let before = serde_json::to_value(editor.document()).unwrap();
    let effects: Vec<_> = (0..2)
        .map(|i| json!([i,"#000000",0,{"mask":"ellipse"}]))
        .collect();
    editor
        .apply(&json!({"effects":effects}).to_string())
        .unwrap();
    assert_eq!(editor.hit(41., 6.), None);
    assert_eq!(editor.hit(81., 6.), None);
    editor.apply(r#""undo""#).unwrap();
    assert_eq!(serde_json::to_value(editor.document()).unwrap(), before);
}
