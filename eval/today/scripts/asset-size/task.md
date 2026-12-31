Write a Sugu script named `main.sg` and give the exact command to run it with `logo.svg` and `team photo.txt` as two file arguments, in that order.

For each filename passed to the script, run the system program `wc` with `-c` and that filename as separate arguments. The first number in its output is the file size in bytes. Print the sum as one line, for example `123 bytes`. If a command fails to start or exits unsuccessfully, exit 1 without printing a total. Otherwise exit 0. Allow only `wc` and give the script no direct file access.
