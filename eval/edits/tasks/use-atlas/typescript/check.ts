import { contactSheet } from "./contact.ts";
import { Pixels, type Size } from "./pixels.ts";

function digest(image: Pixels): number {
  const { width, height } = image.size;
  let sum = width;
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      for (let channel = 0; channel < 4; channel++) {
        sum = (sum * 31 + image.read(x, y, channel)) % 1000003;
      }
    }
  }
  return sum;
}

function exercise(sizes: [number, number][], names: string[], size: Size): void {
  const images = sizes.map(([width, height], at) => new Pixels({ width, height }, [at * 40 + 10, 0, 0, 255]));
  const sheet = contactSheet(images, names, size);
  console.log(sheet.skipped);
  console.log(sheet.image.size.height);
  console.log(digest(sheet.image));
  for (const label of sheet.labels) console.log(label);
}

exercise([[4, 3], [5, 2], [3, 4]], ["cat", "dog", "owl"], { width: 12, height: 20 });
exercise([[4, 3], [30, 1], [6, 2], [2, 9], [9, 2]], ["a", "wide", "b", "tall", "c"], { width: 10, height: 9 });
exercise([], [], { width: 3, height: 3 });
