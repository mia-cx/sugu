for (const n of [0, 7, 1234, 90210, 123456789]) {
  const digits = [...String(n)];
  console.log(digits.reduce((sum, digit) => sum + Number(digit), 0));
  console.log(Number(digits.reverse().join("")));
}
