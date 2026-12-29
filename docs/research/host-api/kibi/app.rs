//! PROTOTYPE: what the editor itself needs for plugins, whichever engine runs
//! them. The engine is `crate::engine`, from `plugins_sugu.rs` or
//! `plugins_lua.rs`.

use super::{Editor, StatusMessage};
use crate::engine;

/// A private copy of the file's lines. A plugin changes this, never the rows.
#[derive(Default)]
pub struct Draft {
    rows: Vec<Vec<u8>>,
    changed: Vec<usize>,
}

impl Draft {
    pub fn count(&self) -> i32 {
        self.rows.len() as i32
    }

    pub fn line(&self, row: i32) -> Result<String, String> {
        let bytes = self.rows.get(row as usize).ok_or("there is no such line")?;
        String::from_utf8(bytes.clone()).map_err(|_| "that line is not UTF-8".into())
    }

    pub fn set(&mut self, row: i32, text: String) -> Result<(), String> {
        *self.rows.get_mut(row as usize).ok_or("there is no such line")? = text.into();
        self.changed.push(row as usize);
        Ok(())
    }
}

/// How a file asks for a command on every save, as in
/// `# on-save: demo/tidy/trim`.
const ON_SAVE: &str = "on-save: ";

impl Editor {
    fn on_save(&self) -> Option<String> {
        let mut lines = self.rows.iter().map(|row| String::from_utf8_lossy(&row.chars));
        lines.find_map(|line| Some(line.split_once(ON_SAVE)?.1.split_whitespace().next()?.into()))
    }

    fn say(&mut self, text: String) {
        self.status_msg = Some(StatusMessage::new(text));
    }

    /// Our choice when a plugin is missing: open the file, say so, save without.
    pub(super) fn plugins_file_opened(&mut self) {
        self.plugins = match engine::open() {
            Ok(plugins) => Some(plugins),
            Err(why) => return self.say(why),
        };
        let Some((id, plugins)) = self.on_save().zip(self.plugins.as_ref()) else { return };
        if let Some(why) = engine::missing(plugins, &id) {
            self.say(format!("This file runs {id} on save, but it {why}"));
        }
    }

    pub(super) fn plugins_before_save(&mut self) -> bool {
        let Some((id, plugins)) = self.on_save().zip(self.plugins.as_ref()) else { return true };
        engine::missing(plugins, &id).is_some() || self.plugin_command(&id)
    }

    /// `plugins ...` manages plugins, anything else runs a command.
    pub(super) fn plugins_prompt(&mut self, line: &str) {
        match (line.strip_prefix("plugins"), &mut self.plugins) {
            (Some(rest), Some(plugins)) => self.overlay = Some(engine::manage(plugins, rest)),
            _ => _ = self.plugin_command(line),
        }
    }

    fn plugin_command(&mut self, id: &str) -> bool {
        let y = self.cursor.y;
        let (Some(row), Some(plugins)) = (self.rows.get(y), &mut self.plugins) else { return true };
        let draft = Draft {
            rows: self.rows.iter().map(|row| row.chars.clone()).collect(),
            changed: Vec::new(),
        };
        let Ok(line) = std::str::from_utf8(&row.chars) else {
            self.say("this line is not UTF-8".into());
            return false;
        };
        let result = engine::command(plugins, id, draft, line).and_then(|(mut draft, line)| {
            draft.set(y as i32, line)?;
            Ok(draft)
        });
        match result {
            Ok(draft) => self.publish(draft),
            Err(why) => {
                self.say(why);
                return false;
            }
        }
        true
    }

    /// Puts every change into the file at once.
    fn publish(&mut self, mut draft: Draft) {
        draft.changed.sort_unstable();
        draft.changed.dedup();
        for y in draft.changed {
            let old =
                std::mem::replace(&mut self.rows[y].chars, std::mem::take(&mut draft.rows[y]));
            self.n_bytes = self.n_bytes + self.rows[y].chars.len() as u64 - old.len() as u64;
        }
        self.update_all_rows();
        self.update_cursor_x_position();
        self.dirty = true;
    }

    pub(super) fn plugins_status(&mut self) {
        let line = self.current_row().and_then(|row| String::from_utf8(row.chars.clone()).ok());
        let (Some(line), Some(plugins)) = (line, &mut self.plugins) else { return };
        let (text, error) = engine::status(plugins, &line);
        self.plugin_status = text;
        if let Some(why) = error {
            self.say(why);
        }
    }
}
