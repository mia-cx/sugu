use sugu_host::Host;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    sugu_host::helper();
    let mut plugins =
        Host::new("interface shout@1\npoint filter: fn(line: String) -> String").open("plugins")?;
    let words: Vec<String> = std::env::args().skip(1).collect();
    if words.first().is_some_and(|word| word == "plugins") {
        print!("{}", plugins.manage(&words[1..].join(" ")));
        return Ok(());
    }
    let mut line = words.join(" ");
    for filter in plugins.at("filter") {
        match plugins.run("filter", &filter.id, (), &[line.as_str().into()]) {
            Ok(((), changed)) => line = changed,
            Err(why) => eprintln!("{why}"),
        }
    }
    println!("{line}");
    Ok(())
}
