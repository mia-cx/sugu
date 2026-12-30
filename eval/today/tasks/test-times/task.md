Our test runner records each test's duration in whole milliseconds. Change `summary` in `durations` to include the total time and the fastest test. For example, given `[8, 2, 5]`, return `3 tests, 15 ms total, 2 ms fastest`.

Keep the existing wording for the count, including `1 test`. For an empty suite return just `0 tests`. Durations can be zero and the total fits in a signed 32-bit integer. Keep the public interface unchanged.
