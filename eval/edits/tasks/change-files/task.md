The `files` module changed: reading now says whether the file exists, and logs the name of a missing one. `palette_files` still uses the old function and no longer compiles.

Update `palette_files`. Give `Loaded` one more field, `missing`, which is true when the file does not exist. A missing file has an empty palette named after the file, and no bad lines. `parse` never reports a missing file. Everything else stays the same.
