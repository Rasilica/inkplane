use super::*;

/// A schema with every type: an enum, a struct and a message that holds itself.
fn schema() -> Schema {
    let mut w = ByteWriter::new();
    let definition = |name: &str, kind: u8, fields: &[(&str, i32, bool, u32)]| {
        let mut w = ByteWriter::new();
        w.write_string(name);
        w.write_byte(kind);
        w.write_var_uint(fields.len() as u32);
        for (name, of, is_list, number) in fields {
            w.write_string(name);
            w.write_var_int(*of);
            w.write_byte((*is_list).into());
            w.write_var_uint(*number);
        }
        w.into_bytes()
    };
    let parts = [
        definition("Color", 0, &[("RED", 0, false, 3), ("BLUE", 0, false, 7)]),
        definition("Point", 1, &[("x", -5, false, 0), ("y", -5, false, 0)]),
        definition(
            "Shape",
            2,
            &[
                ("on", -1, false, 1),
                ("byte", -2, false, 2),
                ("int", -3, false, 3),
                ("uint", -4, false, 4),
                ("text", -6, false, 5),
                ("long", -7, false, 6),
                ("ulong", -8, false, 7),
                ("color", 0, false, 8),
                ("points", 1, true, 9),
                ("bytes", -2, true, 10),
                ("inside", 2, true, 200),
            ],
        ),
        definition("Nothing", 1, &[]),
        definition("Many", 2, &[("nothing", 3, true, 1)]),
    ];
    w.write_var_uint(parts.len() as u32);
    parts.iter().for_each(|part| w.write(part));
    Schema::read(&w.into_bytes()).unwrap()
}

fn point(x: f32, y: f32) -> Value {
    Value::Object([("x", Value::Float(x)), ("y", Value::Float(y))].into_iter().collect())
}

fn shape() -> Value {
    let inner = Value::Object([("uint", Value::Uint(300))].into_iter().collect());
    let fields = [
        ("color", Value::Enum("BLUE")),
        ("on", Value::Bool(true)),
        ("byte", Value::Uint(200)),
        ("int", Value::Int(-70)),
        ("text", Value::Str("가나 a".into())),
        ("long", Value::Int64(i64::MIN)),
        ("ulong", Value::Uint64(u64::MAX)),
        ("points", Value::Array(vec![point(0.0, 1.0), point(-2.5, f32::MAX)])),
        ("bytes", Value::Bytes(vec![0, 255])),
        ("inside", Value::Array(vec![inner])),
    ];
    Value::Object(fields.into_iter().collect())
}

#[test]
fn a_message_reads_back_as_it_was_written_with_its_fields_in_order() {
    let schema = schema();
    let bytes = encode_message("Shape", &shape(), &schema).unwrap();
    let back = decode_message("Shape", &bytes, &schema).unwrap();
    assert_eq!(back, shape());
    assert_eq!(encode_message("Shape", &back, &schema).unwrap(), bytes);
    let start: &[u8] = &[8, 7, 1, 1, 2, 200, 3, 0x8B, 1, 5];
    assert_eq!(&bytes[..10], start, "tags and numbers as the format has them");
}

#[test]
fn numbers_read_back_at_their_limits() {
    let mut w = ByteWriter::new();
    let ints = [0, 1, -1, 63, -64, 1 << 30, -(1 << 30), i32::MAX, i32::MIN];
    let longs = [0, -1, 1 << 55, 1 << 56, i64::MAX, i64::MIN];
    let floats = [0.0, 1.0, -1.0, 0.1, f32::MIN_POSITIVE, f32::MAX, f32::INFINITY];
    ints.iter().for_each(|n| w.write_var_int(*n));
    longs.iter().for_each(|n| w.write_var_int64(*n));
    floats.iter().for_each(|n| w.write_var_float(*n));
    w.write_var_uint(u32::MAX);
    let bytes = w.into_bytes();
    let mut r = ByteReader::new(&bytes);
    assert_eq!(ints.map(|_| r.read_var_int().unwrap()), ints);
    assert_eq!(longs.map(|_| r.read_var_int64().unwrap()), longs);
    assert_eq!(floats.map(|_| r.read_var_float().unwrap()), floats);
    assert_eq!((r.read_var_uint(), r.remaining()), (Ok(u32::MAX), 0));
}

#[test]
fn skipping_ends_where_reading_does() {
    let schema = schema();
    let list = Value::Object([("inside", Value::Array(vec![shape(), shape()]))].into_iter().collect());
    let bytes = encode_message("Shape", &list, &schema).unwrap();
    let mut read = Decoder::new(&bytes, &schema);
    let field = read.next("Shape").unwrap().unwrap();
    assert_eq!((field.name, read.input.read_var_uint()), ("inside", Ok(2)));
    let start = read.input.pos();
    read.skip(field).unwrap();
    let end = read.input.pos();
    assert_eq!(Decoder::new(&bytes[start..end], &schema).entry(field).unwrap(), shape());
    assert_eq!(read.entry(field).unwrap(), shape());
    assert!(read.next("Shape").unwrap().is_none());
}

#[test]
fn arrays_larger_than_the_remaining_budget_stop_before_the_first_item() {
    let schema = schema();
    let data = [9, 3, 0, 0, 0, 0, 0, 0, 0];
    let mut d = Decoder::within(&data, &schema, 2);
    assert!(d.message("Shape").unwrap_err().contains("more values"));
    assert_eq!(d.input.pos(), 2);
}

#[test]
fn damaged_data_is_an_error() {
    let schema = schema();
    let bytes = encode_message("Shape", &shape(), &schema).unwrap();
    for end in 0..bytes.len() {
        assert!(decode_message("Shape", &bytes[..end], &schema).is_err(), "cut at {end}");
    }
    for at in 0..bytes.len() {
        for flip in [1, 0x80, 0xFF] {
            let damaged: Vec<u8> = bytes.iter().enumerate().map(|(i, b)| if i == at { b ^ flip } else { *b }).collect();
            let _ = decode_message("Shape", &damaged, &schema);
        }
    }
    let deep = [[200, 1, 1].repeat(100), vec![0]].concat();
    assert!(decode_message("Shape", &deep, &schema).unwrap_err().contains("deep"));
    // Four billion values that take no bytes.
    let many = [1, 0xFF, 0xFF, 0xFF, 0xFF, 15, 0];
    assert!(decode_message("Many", &many, &schema).unwrap_err().contains("more values"));
    let mut read = Decoder::new(&many, &schema);
    let field = read.next("Many").unwrap().unwrap();
    read.input.read_var_uint().unwrap();
    assert!((0..5000).try_for_each(|_| read.skip(field)).is_err());
    assert!(Schema::read(&[200, 1]).is_err());
}

#[test]
fn values_of_the_wrong_type_are_not_written() {
    let schema = schema();
    let one = |name: &str, value: Value| Value::Object([(name, value)].into_iter().collect());
    for value in [
        one("on", Value::Uint(1)),
        one("byte", Value::Uint(256)),
        one("points", point(0.0, 0.0)),
        one("bytes", Value::Array(vec![])),
        one("color", Value::Enum("GREEN")),
        one("unknown", Value::Null),
        Value::Null,
    ] {
        assert!(encode_message("Shape", &value, &schema).is_err(), "{value:?}");
    }
}

#[test]
fn values_of_another_schema_are_made_to_fit() {
    let schema = schema();
    let Value::Object(whole) = shape() else { unreachable!() };
    assert_eq!(schema.fit_message("Shape", whole), shape(), "what fits stays as it is");

    let object = |fields: Vec<(&'static str, Value)>| Value::Object(fields.into_iter().collect());
    let other = vec![
        ("unknown", Value::Bool(true)),
        ("color", Value::Enum("GREEN")),
        ("on", Value::Uint(1)),
        ("byte", Value::Uint(256)),
        ("int", Value::Uint(7)),
        ("uint", Value::Int(7)),
        ("long", Value::Uint(7)),
        ("points", Value::Array(vec![object(vec![("x", Value::Int(-2))]), object(vec![("y", Value::Uint(3)), ("z", Value::Uint(1))])])),
        ("bytes", Value::Array(vec![Value::Uint(1)])),
    ];
    let fitted = object(vec![("int", Value::Int(7)), ("uint", Value::Uint(7)), ("points", Value::Array(vec![point(-2.0, 0.0), point(0.0, 3.0)]))]);
    assert_eq!(schema.fit_message("Shape", other.into_iter().collect()), fitted);
    for (name, value) in [("int", Value::Uint(u32::MAX)), ("uint", Value::Int(-1)), ("inside", Value::Bytes(vec![1]))] {
        assert_eq!(schema.fit_message("Shape", [(name, value)].into_iter().collect()), object(vec![]), "{name}");
    }
    assert_eq!(schema.fit_message("Missing", Fields::new()), object(vec![]));
}
