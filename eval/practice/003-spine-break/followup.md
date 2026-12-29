We can print a hyphen now. Treat an unescaped `~` as another possible
break. It disappears like a bar unless you choose that mark to split on,
in which case print a single `-` at the end of the first line. That
hyphen takes one space. Still take the last usable mark in input order,
even if several marks are together. A literal tilde is now `\~`.
