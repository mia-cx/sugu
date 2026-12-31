Write a Sugu script named `main.sg` and give the exact command to run it in the current folder.

Print a cue sheet for a radio show. Read `tracks.json`, a JSON array in play order. Each object has a string `title`, a positive integer `seconds` and sometimes a boolean `skip`. Leave out tracks marked true. For every other track print its starting time in whole seconds from the start of the show, a space and its title on one line. The first track starts at 0. Skipped tracks take no time. Finish with `total`, a space and the total duration in seconds, even for an empty show.

Exit 0 on success. If reading or decoding fails, exit 1 without a cue sheet. Grant only read access to this folder.
