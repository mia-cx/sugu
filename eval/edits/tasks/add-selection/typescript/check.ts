import { Pixels } from "./pixels.ts";
import { Selection } from "./selection.ts";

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

function ramp(): Pixels {
  const image = new Pixels({ width: 6, height: 5 });
  for (let at = 0; at < 120; at++) {
    image.write(Math.trunc(at / 4) % 6, Math.trunc(at / 24), at % 4, at * 2 + 1);
  }
  return image;
}

function exercise(x: number, y: number, width: number, height: number, flip: boolean, toX: number, toY: number): void {
  const image = ramp();
  const held = Selection.lift(image, x, y, width, height);
  console.log(digest(image));
  console.log(held.area());
  if (flip) held.mirror();
  held.drop(image, toX, toY);
  console.log(digest(image));
}

exercise(1, 1, 3, 2, false, 1, 1);
exercise(1, 1, 3, 2, true, 2, 3);
exercise(0, 0, 6, 5, true, -2, 1);
exercise(5, 4, 1, 1, false, 0, 0);
exercise(2, 0, 4, 3, true, 4, 3);
