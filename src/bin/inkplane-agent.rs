//! One JSON command per line on stdin. Only a complete project goes to stdout.
#[path = "agent/design.rs"]
mod design;
#[path = "agent/mcp.rs"]
mod mcp;
use inkplane::Project;
use serde_json::{Value, json};
use std::io::{self, Read, Write};

const LIMIT: usize = 4 * 1024 * 1024;

fn used_assets(book: &Value, assets: &Value) -> Result<Option<Value>, &'static str> {
    let mut used = serde_json::Map::new();
    for frame in book["frames"].as_array().unwrap() {
        for layer in frame["layers"].as_array().unwrap() {
            if let Some(id) = layer["image"]["id"].as_u64() {
                let key = id.to_string();
                let data = assets.get(&key).ok_or("missing image asset")?;
                used.entry(key).or_insert_with(|| data.clone());
            }
        }
    }
    Ok((!used.is_empty()).then_some(Value::Object(used)))
}

fn run(input: impl Read) -> Result<Vec<u8>, (usize, &'static str)> {
    let mut commands = String::new();
    input
        .take(LIMIT as u64 + 1)
        .read_to_string(&mut commands)
        .map_err(|_| (0, "cannot read UTF-8 commands"))?;
    if commands.len() > LIMIT {
        return Err((0, "input exceeds 4 MiB"));
    }
    if commands.is_empty() {
        return Err((0, "empty input"));
    }
    let mut project = Project::default();
    let mut assets = None;
    for (i, command) in commands.lines().enumerate() {
        if i >= 1024 {
            return Err((i + 1, "too many commands"));
        }
        let normalized;
        let command = if command.contains("assets") || assets.is_some() {
            let mut value: serde_json::Value =
                serde_json::from_str(command).map_err(|_| (i + 1, "invalid format"))?;
            if let Some(book) = value.get_mut("load") {
                assets = design::detach_assets(book).map_err(|e| (i + 1, e))?;
            } else if value.get("open").is_some() {
                assets = None;
            }
            normalized = value.to_string();
            &normalized
        } else {
            command
        };
        project.apply(command).map_err(|error| (i + 1, error))?;
    }
    let mut output = Vec::new();
    if let Some(assets) = assets {
        let mut book = json!(project.snapshot());
        if let Some(used) = used_assets(&book, &assets).map_err(|e| (0, e))? {
            book["assets"] = used;
        }
        serde_json::to_writer(&mut output, &book)
    } else {
        serde_json::to_writer(&mut output, &project.snapshot())
    }
    .map_err(|_| (0, "serialization failed"))?;
    if output.len() > LIMIT {
        return Err((0, "project exceeds 4 MiB"));
    }
    Ok(output)
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some("mcp") {
        if let Err(e) = mcp::serve() {
            eprintln!("{e}");
            std::process::exit(1)
        }
        return;
    }
    let mode = std::env::args().nth(1);
    if matches!(
        mode.as_deref(),
        Some("design" | "compose" | "explore" | "pages")
    ) {
        let mut input = Vec::new();
        let result = io::stdin()
            .take(LIMIT as u64 + 1)
            .read_to_end(&mut input)
            .map_err(|_| "read failed")
            .and_then(|n| {
                if n > LIMIT {
                    Err("input too large")
                } else {
                    serde_json::from_slice(&input).map_err(|_| "invalid JSON")
                }
            })
            .and_then(|value| match mode.as_deref() {
                Some("compose") => design::compose(value).and_then(design::compile),
                Some("explore") => design::explore(value),
                Some("pages") => design::pages(value),
                _ => design::compile(value),
            });
        match result {
            Ok(v) => println!("{v}"),
            Err(e) => {
                eprintln!("{}", json!({"error":e}));
                std::process::exit(1)
            }
        }
        return;
    }
    let result = run(io::stdin().lock()).and_then(|output| {
        io::stdout()
            .lock()
            .write_all(&output)
            .map_err(|_| (0, "write failed"))
    });
    if let Err((line, error)) = result {
        eprintln!("{}", json!({"line":line,"error":error}));
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_reload_and_report_the_failing_line() {
        let output = run(b"{\"paper\":[320,480,\"#ffffff\"]}\n\"copyframe\"".as_slice()).unwrap();
        let book: serde_json::Value = serde_json::from_slice(&output).unwrap();
        assert_eq!(book["frames"][1]["width"], 320);
        let input = json!({"load":book}).to_string();
        assert_eq!(run(input.as_bytes()).unwrap(), output);
        assert_eq!(
            run(b"\"copyframe\"\n{\"frame\":9}".as_slice())
                .unwrap_err()
                .0,
            2
        );
        assert!(run("".as_bytes()).is_err());
        assert!(run(&[255][..]).is_err());
        assert!(run(io::repeat(b' ')).is_err());
        assert_eq!(
            run("{\"frame\":0}\n".repeat(1025).as_bytes())
                .unwrap_err()
                .0,
            1025
        );
    }
}
