//! `cocsim-battle <tables.json> <input.json>... [--trace] [--digest] [--end SUB]` prints one result JSON line per
//! input. The files are what python/cocsim/inputs.py builds, and most users want the Python command `cocsim`.
use cocsim::api::{Options, Tables};
use serde_json::Value;

fn read(path: &str) -> Value {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| fail(&format!("{path}: {e}")));
    serde_json::from_str(&text).unwrap_or_else(|e| fail(&format!("{path}: {e}")))
}

fn fail(why: &str) -> ! {
    eprintln!("cocsim-battle: {why}");
    std::process::exit(2)
}

fn main() {
    let (mut files, mut opt, mut args) = (Vec::new(), Options::default(), std::env::args().skip(1));
    while let Some(a) = args.next() {
        match a.as_str() {
            "--trace" => opt.trace = true,
            "--digest" => opt.digest = true,
            "--end" => opt.end = Some(args.next().and_then(|n| n.parse().ok()).unwrap_or_else(|| fail("--end SUB"))),
            _ => files.push(a),
        }
    }
    let [tables, inputs @ ..] = files.as_slice() else { fail("usage: cocsim-battle <tables.json> <input.json>...") };
    let tables = Tables::new(&read(tables));
    let mut failed = false;
    for path in inputs {
        match tables.run(&read(path), opt) {
            Ok(out) => println!("{out}"),
            Err(why) => {
                eprintln!("cocsim-battle: {path}: {why}");
                failed = true;
            }
        }
    }
    std::process::exit(failed as i32);
}
