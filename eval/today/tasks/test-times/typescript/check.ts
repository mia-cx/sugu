import { summary } from "./durations.ts";

for (const times of [[], [17], [12, 3, 21, 6], [4, 6, 0], [1000000000, 1000000000]]) {
  console.log(summary(times));
}
