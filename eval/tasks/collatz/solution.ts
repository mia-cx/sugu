function steps(n: number): number {
  let count = 0;
  while (n !== 1) {
    n = n % 2 === 0 ? n / 2 : 3 * n + 1;
    count++;
  }
  return count;
}
for (let n = 1; n <= 10; n++) console.log(steps(n));
let best = 1;
let bestSteps = 0;
for (let n = 1; n < 10000; n++) {
  const count = steps(n);
  if (count > bestSteps) [best, bestSteps] = [n, count];
}
console.log(best);
console.log(bestSteps);
