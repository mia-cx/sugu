function divisorSum(n: number): number {
  let sum = 0;
  for (let d = 1; d < n; d++) if (n % d === 0) sum += d;
  return sum;
}
for (let n = 2; n < 10000; n++) if (divisorSum(n) === n) console.log(n);
let abundant = 0;
for (let n = 1; n < 1000; n++) if (divisorSum(n) > n) abundant++;
console.log(abundant);
