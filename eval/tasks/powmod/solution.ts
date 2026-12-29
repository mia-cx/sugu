function powmod(base: number, exponent: number, modulus: number): number {
  let result = 1 % modulus;
  base %= modulus;
  while (exponent > 0) {
    if (exponent % 2 === 1) result = (result * base) % modulus;
    base = (base * base) % modulus;
    exponent = Math.trunc(exponent / 2);
  }
  return result;
}
console.log(powmod(2, 10, 1000));
console.log(powmod(3, 200, 40009));
console.log(powmod(7, 123456, 30011));
console.log(powmod(10, 0, 7));
