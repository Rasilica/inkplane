use super::*;
use crate::node::{Align, Axis, Constraint, Grid, Justify, Stack, Style, TextBlock, Track, TrackKind};
use crate::{id::Id, text::Fonts};

fn texts() -> Texts {
    let mut fonts = Fonts::new(false);
    fonts.add(include_bytes!("../../assets/fonts/Inter.ttf").to_vec());
    Texts::new(fonts)
}

fn leaf(w: f32, h: f32) -> Node {
    Node { size: [w, h], ..Node::new(Kind::Rectangle, "") }
}

fn frame(w: f32, h: f32, stack: Stack) -> Node {
    Node { size: [w, h], stack: Some(Arc::new(stack)), ..Node::new(Kind::Frame, "") }
}

fn grow(mut node: Node) -> Node {
    node.item_mut().grow = 1.0;
    node
}

fn stretch(mut node: Node) -> Node {
    node.item_mut().align = SelfAlign::Stretch;
    node
}

/// Lay out a parent with its children and return their boxes, the parent's first.
fn run(parent: Node, children: Vec<Node>) -> Vec<[f32; 4]> {
    let mut texts = texts();
    let mut tree = Tree { items: Vec::new(), host: &mut texts };
    let root = tree.push(Item { dirty: true, ..Item::new(Arc::new(parent)) });
    for child in children {
        let measure = child.kind == Kind::Text;
        let index = tree.push(Item { dirty: true, measure, ..Item::new(Arc::new(child)) });
        tree.items[root].children.push(index);
    }
    tree.arrange(root, [None, None]);
    tree.items
        .iter()
        .map(|item| {
            let b = place::bounds(item.transform, item.size);
            [b.x0 as f32, b.y0 as f32, b.width() as f32, b.height() as f32]
        })
        .collect()
}

fn text(content: &str, resize: TextResize, width: f32) -> Node {
    let block = TextBlock {
        characters: content.into(),
        style: Arc::new(Style { size: 20.0, ..Style::default() }),
        resize,
        ..TextBlock::default()
    };
    let mut node = Node { size: [width, 1.0], ..Node::new(Kind::Text, "") };
    node.extra_mut().text = Some(Arc::new(block));
    node
}

#[test]
fn hugging_rows_wrap_their_children_with_gap_and_padding() {
    let stack = Stack { gap: 10.0, padding: [1.0, 2.0, 3.0, 4.0], hug_primary: true, hug_counter: true, ..Stack::default() };
    let out = run(frame(0.0, 0.0, stack), vec![leaf(30.0, 20.0), leaf(40.0, 50.0)]);
    assert_eq!(out, [[0.0, 0.0, 86.0, 54.0], [4.0, 1.0, 30.0, 20.0], [44.0, 1.0, 40.0, 50.0]]);
}

#[test]
fn fill_children_share_what_fixed_ones_leave_within_their_limits() {
    let stack = Stack { gap: 10.0, ..Stack::default() };
    let mut limited = grow(leaf(1.0, 10.0));
    limited.item_mut().max[0] = Some(50.0);
    let out = run(frame(300.0, 100.0, stack), vec![leaf(80.0, 10.0), limited, stretch(grow(leaf(1.0, 10.0)))]);
    assert_eq!(out[2], [90.0, 0.0, 50.0, 10.0]);
    assert_eq!(out[3], [150.0, 0.0, 150.0, 100.0]);
}

#[test]
fn fill_shares_the_space_inside_visible_borders() {
    use crate::node::{Paint, Rgba, StrokeAlign};
    let mut card = grow(frame(20.0, 10.0, Stack::default()));
    card.strokes = Arc::from([Paint::solid(Rgba([1.0; 4]))]);
    card.stroke_mut().takes_space = true;
    card.stroke_mut().align = StrokeAlign::Inside;
    card.stroke_mut().weight = 1.5;
    let row = frame(103.0, 20.0, Stack::default());
    let out = run(row.clone(), vec![grow(leaf(10.0, 10.0)), card.clone()]);
    assert_eq!([out[1][2], out[2][2]], [50.0, 53.0]);
    card.item_mut().max[0] = Some(40.0);
    let out = run(row, vec![grow(leaf(10.0, 10.0)), card]);
    assert_eq!([out[1][2], out[2][2]], [63.0, 40.0]);
}

#[test]
fn space_between_spreads_children_and_leaves_a_single_one_at_the_start() {
    let stack = |n: f32| Stack { justify: Justify::Between, align: Align::Center, gap: n, ..Stack::default() };
    let out = run(frame(200.0, 60.0, stack(99.0)), vec![leaf(20.0, 20.0), leaf(20.0, 40.0), leaf(20.0, 60.0)]);
    assert_eq!([out[1][0], out[2][0], out[3][0]], [0.0, 90.0, 180.0]);
    assert_eq!([out[1][1], out[2][1], out[3][1]], [20.0, 10.0, 0.0]);
    assert_eq!(run(frame(200.0, 60.0, stack(0.0)), vec![leaf(20.0, 20.0)])[1][0], 0.0);
}

#[test]
fn negative_gaps_overlap_and_end_alignment_packs_to_the_end() {
    let stack = Stack { gap: -5.0, justify: Justify::Max, align: Align::Max, ..Stack::default() };
    let out = run(frame(100.0, 30.0, stack), vec![leaf(20.0, 20.0), leaf(20.0, 20.0)]);
    assert_eq!([out[1], out[2]], [[65.0, 10.0, 20.0, 20.0], [80.0, 10.0, 20.0, 20.0]]);
}

#[test]
fn a_text_that_fills_the_width_wraps_and_pushes_the_next_layer_down() {
    let stack = Stack { axis: Axis::Vertical, gap: 8.0, hug_primary: true, ..Stack::default() };
    let words = stretch(text("one two three four five six", TextResize::Height, 10.0));
    let out = run(frame(120.0, 0.0, stack), vec![words, leaf(10.0, 10.0)]);
    let height = out[1][3];
    assert_eq!(out[1][2], 120.0);
    assert!(height > 40.0);
    assert_eq!(out[2][1], height + 8.0);
    assert_eq!(out[0][3], height + 18.0);
}

#[test]
fn wrapping_starts_a_new_line_and_spreads_lines() {
    let stack = Stack { wrap: true, gap: 10.0, counter_gap: Some(4.0), hug_counter: true, ..Stack::default() };
    let children = || (0..5).map(|_| leaf(40.0, 20.0)).collect::<Vec<_>>();
    let out = run(frame(100.0, 0.0, stack.clone()), children());
    assert_eq!(out[0][3], 3.0 * 20.0 + 2.0 * 4.0);
    assert_eq!(out[3], [0.0, 24.0, 40.0, 20.0]);
    let spread = Stack { hug_counter: false, lines_between: true, ..stack };
    assert_eq!(run(frame(100.0, 200.0, spread), children())[5][1], 180.0);
}

#[test]
fn absolute_and_hidden_children_do_not_take_part() {
    let stack = Stack { gap: 10.0, hug_primary: true, ..Stack::default() };
    let hidden = Node { visible: false, ..leaf(500.0, 10.0) };
    let mut badge = Node { transform: Matrix::at(90.0, -5.0), constraints: [Constraint::Max, Constraint::Min], ..leaf(10.0, 10.0) };
    badge.item_mut().absolute = true;
    let out = run(frame(100.0, 40.0, stack), vec![leaf(30.0, 10.0), hidden, badge, leaf(30.0, 10.0)]);
    assert_eq!(out[0][2], 70.0);
    assert_eq!(out[4][0], 40.0);
    // The badge keeps its distance from the right edge.
    assert_eq!(out[3][0], 60.0);
}

#[test]
fn constraints_follow_a_resized_parent() {
    use Constraint::*;
    let rules = [Min, Max, Center, Stretch, Scale];
    let got = rules.map(|rule| place::constrain(rule, 10.0, 20.0, 100.0, 200.0));
    assert_eq!(got, [(10.0, 20.0), (110.0, 20.0), (60.0, 20.0), (10.0, 120.0), (20.0, 40.0)]);
}

#[test]
fn nested_stacks_resize_from_the_inside_out() {
    let mut texts = texts();
    let mut tree = Tree { items: Vec::new(), host: &mut texts };
    let hug = Stack { hug_primary: true, hug_counter: true, padding: [10.0; 4], ..Stack::default() };
    let mut add = |node: Node, parent: Option<usize>| {
        let index = tree.push(Item { dirty: true, ..Item::new(Arc::new(node)) });
        if let Some(parent) = parent {
            tree.items[parent].children.push(index);
        }
        index
    };
    let page = add(frame(500.0, 0.0, Stack { axis: Axis::Vertical, hug_primary: true, ..Stack::default() }), None);
    let row = add(stretch(frame(0.0, 0.0, Stack { hug_counter: true, ..Stack::default() })), Some(page));
    let card = add(grow(frame(0.0, 0.0, hug)), Some(row));
    add(leaf(30.0, 70.0), Some(card));
    let side = add(stretch(leaf(100.0, 1.0)), Some(row));
    tree.arrange(page, [None, None]);
    assert_eq!(tree.items[page].size, [500.0, 90.0]);
    assert_eq!(tree.items[card].size, [400.0, 90.0]);
    assert_eq!(tree.items[side].size, [100.0, 90.0]);
    assert_eq!(tree.items[side].transform.x(), 400.0);
}

#[test]
fn unchanged_boxes_are_left_alone() {
    let mut texts = texts();
    let mut tree = Tree { items: Vec::new(), host: &mut texts };
    // Stored positions a layout would not produce.
    let root = tree.push(Item::new(Arc::new(frame(100.0, 100.0, Stack::default()))));
    let child = tree.push(Item::new(Arc::new(Node { transform: Matrix::at(33.0, 7.0), ..leaf(10.0, 10.0) })));
    tree.items[root].children.push(child);
    tree.arrange(root, [Some(100.0), None]);
    assert_eq!(tree.items[child].transform.x(), 33.0);
}

#[test]
fn turned_children_take_the_room_of_their_bounding_box() {
    let quarter = Matrix::from_affine(kurbo::Affine::rotate(std::f64::consts::FRAC_PI_2));
    let stack = Stack { hug_primary: true, hug_counter: true, ..Stack::default() };
    let out = run(frame(0.0, 0.0, stack), vec![Node { transform: quarter, ..leaf(50.0, 10.0) }, leaf(5.0, 5.0)]);
    assert!((out[0][2] - 15.0).abs() < 1e-3 && (out[0][3] - 50.0).abs() < 1e-3);
    assert!(out[1][0].abs() < 1e-3 && (out[2][0] - 10.0).abs() < 1e-3);
}

#[test]
fn baseline_alignment_lines_up_text() {
    let stack = Stack { align: Align::Baseline, hug_primary: true, hug_counter: true, ..Stack::default() };
    let mut small = text("a", TextResize::WidthAndHeight, 1.0);
    Arc::make_mut(&mut small.text_mut().unwrap().style).size = 10.0;
    let out = run(frame(0.0, 0.0, stack), vec![text("A", TextResize::WidthAndHeight, 1.0), small]);
    assert_eq!(out[1][1], 0.0);
    // Inter: baselines at 19.3 and 9.7, which texts are drawn on as 19 and 10.
    assert_eq!(out[2][1], 9.0, "{out:?}");
}

#[test]
fn locked_proportions_follow_the_axis_that_is_filled() {
    let mut photo = grow(leaf(40.0, 20.0));
    photo.item_mut().aspect = Some([2.0, 1.0]);
    let out = run(frame(300.0, 100.0, Stack::default()), vec![photo]);
    assert_eq!(out[1], [0.0, 0.0, 300.0, 150.0]);
}

#[test]
fn groups_scale_their_children() {
    let mut texts = texts();
    let mut tree = Tree { items: Vec::new(), host: &mut texts };
    let group = tree.push(Item::new(Arc::new(Node { size: [100.0, 50.0], ..Node::new(Kind::Group, "") })));
    let child = tree.push(Item::new(Arc::new(Node { transform: Matrix::at(50.0, 10.0), ..leaf(20.0, 20.0) })));
    tree.items[group].children.push(child);
    tree.arrange(group, [Some(200.0), Some(100.0)]);
    let item = &tree.items[child];
    assert_eq!((item.transform.x(), item.transform.y(), item.size), (100.0, 20.0, [40.0, 40.0]));
}

#[test]
fn grids_size_tracks_and_place_children() {
    let track = |n: u32, kind, value| Track { id: Id::new(9, n), order: "".into(), min: (kind, value), max: (kind, value) };
    let grid = Grid {
        columns: vec![track(1, TrackKind::Fixed, 100.0), track(2, TrackKind::Flex, 1.0), track(3, TrackKind::Flex, 3.0)],
        rows: vec![track(4, TrackKind::Hug, 0.0)],
        column_gap: 10.0,
        row_gap: 5.0,
    };
    let stack = Stack { axis: Axis::Grid, hug_counter: true, grid: Some(Arc::new(grid)), ..Stack::default() };
    let children = vec![leaf(20.0, 40.0), grow(leaf(1.0, 10.0)), leaf(5.0, 5.0), leaf(7.0, 7.0)];
    let out = run(frame(520.0, 0.0, stack), children);
    assert_eq!(out[0][3], 40.0 + 5.0 + 7.0);
    assert_eq!(out[2], [110.0, 0.0, 100.0, 10.0]);
    assert_eq!(out[3][0], 220.0);
    // The fourth child starts a row of its own.
    assert_eq!(out[4], [0.0, 45.0, 7.0, 7.0]);
}

#[test]
fn padding_larger_than_the_frame_still_centres_its_content() {
    let stack = Stack {
        axis: Axis::Vertical,
        justify: Justify::Center,
        padding: [40.0, 0.0, 40.0, 0.0],
        ..Stack::default()
    };
    let boxes = run(frame(100.0, 56.0, stack), vec![leaf(10.0, 20.0)]);
    assert_eq!(boxes[1][1], 18.0);
}

#[test]
fn a_filling_layer_without_room_keeps_one_pixel() {
    let stack = Stack { axis: Axis::Vertical, ..Stack::default() };
    let boxes = run(frame(80.0, 80.0, stack), vec![grow(leaf(80.0, 5.0)), leaf(80.0, 80.0)]);
    assert_eq!((boxes[1][3], boxes[2][1]), (1.0, 1.0));
}

#[test]
fn constraints_look_through_groups() {
    let mut texts = texts();
    let mut tree = Tree { items: Vec::new(), host: &mut texts };
    let plain = Node { size: [100.0, 100.0], ..Node::new(Kind::Frame, "") };
    let root = tree.push(Item::new(Arc::new(plain)));
    let at = |x: f64, kind| Node { size: [20.0, 20.0], transform: Matrix::at(x, 10.0), ..Node::new(kind, "") };
    let mut group = at(40.0, Kind::Group);
    group.size = [50.0, 20.0];
    let group = tree.push(Item::new(Arc::new(group)));
    let left = Node { transform: Matrix::at(0.0, 0.0), ..at(0.0, Kind::Rectangle) };
    let right = Node { transform: Matrix::at(30.0, 0.0), constraints: [Constraint::Max, Constraint::Min], ..left.clone() };
    for child in [left, right] {
        let child = tree.push(Item::new(Arc::new(child)));
        tree.items[group].children.push(child);
    }
    tree.items[root].children.push(group);
    tree.arrange(root, [Some(200.0), None]);
    let x = |i: usize| tree.items[i].transform.x();
    assert_eq!((x(1), x(2), x(3), tree.items[1].size), (40.0, 0.0, 130.0, [150.0, 20.0]));
}

#[test]
fn a_group_follows_a_child_that_moved() {
    let mut texts = texts();
    let mut tree = Tree { items: Vec::new(), host: &mut texts };
    let group = Node { size: [50.0, 20.0], transform: Matrix::at(10.0, 10.0), ..Node::new(Kind::Group, "") };
    let group = tree.push(Item { dirty: true, ..Item::new(Arc::new(group)) });
    let child = Node { size: [20.0, 20.0], transform: Matrix::at(-5.0, 4.0), ..Node::new(Kind::Rectangle, "") };
    let child = tree.push(Item::new(Arc::new(child)));
    tree.items[group].children.push(child);
    tree.arrange(group, [None, None]);
    let (g, c) = (&tree.items[0], &tree.items[1]);
    assert_eq!((g.transform.x(), g.transform.y(), g.size), (5.0, 14.0, [20.0, 20.0]));
    assert_eq!((c.transform.x(), c.transform.y()), (0.0, 0.0));
}

#[test]
fn a_box_that_follows_its_text_has_a_whole_size() {
    for (size, height) in [(16.0, 19.0), (11.0, 13.0), (100.0, 121.0)] {
        let mut one = text("Label", TextResize::WidthAndHeight, 1.0);
        let style = Arc::make_mut(&mut one.text_mut().unwrap().style);
        (style.size, style.font.family) = (size, "Inter".into());
        let out = run(frame(0.0, 0.0, Stack::default()), vec![one]);
        assert_eq!((out[1][3], out[1][2].fract()), (height, 0.0), "{size}");
    }
}

#[test]
fn a_group_is_as_large_as_its_mask_and_what_lies_below_it() {
    let mut texts = texts();
    let mut tree = Tree { items: Vec::new(), host: &mut texts };
    let at = |x: f64, w: f32| Node { transform: Matrix::at(x, 0.0), ..leaf(w, 20.0) };
    let mut mask = at(10.0, 30.0);
    mask.mask = Some(crate::node::MaskKind::Alpha);
    let group = Node { size: [1.0, 1.0], ..Node::new(Kind::Group, "") };
    tree.push(Item { dirty: true, ..Item::new(Arc::new(group)) });
    for child in [at(5.0, 10.0), mask, at(-50.0, 400.0)] {
        let child = tree.push(Item::new(Arc::new(child)));
        tree.items[0].children.push(child);
    }
    tree.arrange(0, [None, None]);
    assert_eq!((tree.items[0].transform.x(), tree.items[0].size), (5.0, [35.0, 20.0]));
}

#[test]
fn locked_proportions_change_from_where_the_layer_is_held() {
    // Figma scales the width with the frame and keeps the distance of the middle from the middle.
    let y = |vertical| {
        let mut texts = texts();
        let mut tree = Tree { items: Vec::new(), host: &mut texts };
        tree.push(Item::new(Arc::new(Node { size: [56.0, 56.0], ..Node::new(Kind::Frame, "") })));
        let mut mark = Node { transform: Matrix::at(0.0, 5.6), ..leaf(11.2, 11.2) };
        mark.constraints = [Constraint::Scale, vertical];
        mark.item_mut().aspect = Some([1.0, 1.0]);
        let mark = tree.push(Item::new(Arc::new(mark)));
        tree.items[0].children.push(mark);
        tree.arrange(0, [Some(48.0), Some(48.0)]);
        let mark = &tree.items[mark];
        assert!((mark.size[1] - 9.6).abs() < 1e-3, "{:?}", mark.size);
        (mark.transform.y() * 100.0).round() / 100.0
    };
    assert_eq!((y(Constraint::Min), y(Constraint::Center), y(Constraint::Max)), (5.6, 2.4, -0.8));
}
