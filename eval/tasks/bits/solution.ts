for (const n of [1, 12, 255, 1024, 2147483647]) {
  const binary = n.toString(2);
  console.log(binary.replaceAll("0", "").length);
  console.log(binary.length);
}
