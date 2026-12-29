//! PROTOTYPE: Sugu plugins for kibi.

use sugu_host::{Failure, Host};

use crate::editor::Draft;

pub type Plugins = sugu_host::Plugins<Draft>;

pub fn open() -> Result<Plugins, String> {
    Host::new(include_str!("editor.sg"))
        .bind("lineCount", |draft: &mut Draft, ()| Ok(draft.count()))
        .bind("lineAt", |draft: &mut Draft, (row,): (i32,)| draft.line(row))
        .bind("setLine", |draft: &mut Draft, (row, text): (i32, String)| draft.set(row, text))
        .open(env!("PLUGIN_FOLDER"))
}

pub fn missing(plugins: &Plugins, id: &str) -> Option<&'static str> {
    plugins.missing(id).map(|why| why.text())
}

pub fn manage(plugins: &mut Plugins, line: &str) -> String {
    plugins.manage(line)
}

pub fn command(
    plugins: &mut Plugins,
    id: &str,
    draft: Draft,
    line: &str,
) -> Result<(Draft, String), String> {
    plugins.run("command", id, draft, &[line.into()]).map_err(|why: Failure| why.to_string())
}

pub fn status(plugins: &mut Plugins, line: &str) -> (String, Option<String>) {
    let (mut text, mut error) = (String::new(), None);
    for add in plugins.at("status") {
        let id = add.id;
        match plugins.run::<String>("status", &id, Draft::default(), &[line.into()]) {
            Ok((_, out)) => text += &format!(" {}: {out}", id.rsplit('/').next().unwrap_or(&id)),
            Err(why) => error = Some(why.to_string()),
        }
    }
    (text, error)
}
