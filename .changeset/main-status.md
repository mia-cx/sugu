---
"@sugu/web": patch
---

`main` can return `Result<Int, String>` to choose its status and still report an error, which ends the program with status 2.
