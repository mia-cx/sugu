use crate::report::passed;

pub fn run() {
    for name in ["run.json", "missing.json", "broken.json", "old.json", "empty.json", "last run.json"] {
        match passed(name) {
            Ok(count) => println!("{count}"),
            Err(message) => println!("{message}"),
        }
    }
}
