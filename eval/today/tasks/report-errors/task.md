The test dashboard shows zero passes when the report has no `passed` field. Other failures show a message with no file name. Change `passed` in `report` so all three failures identify the file.

For a file named `run.json`, use these exact messages, replacing the name with the one supplied by the caller.

- Reading fails — `cannot read run.json`
- Parsing fails — `invalid JSON in run.json`
- The field is absent — `missing passed in run.json`

Keep returning the count on success, including zero. Keep the public interface and use the existing reader.
