let c = 1;
for (let k = 0; k <= 20; k++) {
  console.log(c);
  c = Math.trunc((c * (20 - k)) / (k + 1));
}
