for (const n of [0, 1, 15, 16, 1000000, 2147483647]) {
  let root = 0;
  while ((root + 1) ** 2 <= n) root++;
  console.log(root);
}
