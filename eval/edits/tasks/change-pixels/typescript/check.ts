import { type Diffusion, diffuse, ordered } from "./dither.ts";
import { Palette } from "./palette.ts";
import { Pixels } from "./pixels.ts";

function digest(image: Pixels): number {
  const { width, height } = image.size;
  let sum = width;
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const c = image.read({ x, y });
      for (const value of [c.red, c.green, c.blue, c.alpha]) {
        sum = (sum * 31 + value) % 1000003;
      }
    }
  }
  return sum;
}

function ramp(): Pixels {
  const image = new Pixels({ width: 9, height: 7 });
  for (let y = 0; y < 7; y++) {
    for (let x = 0; x < 9; x++) {
      image.write({ x, y }, { red: x * 30, green: y * 25 + x, blue: 200 - x * y, alpha: 40 + x });
    }
  }
  return image;
}

function colors(): Palette {
  const colors = Palette.standard();
  colors.add({ red: 200, green: 40, blue: 60 });
  colors.add({ red: 30, green: 90, blue: 180 });
  return colors;
}

function diffused(options: Diffusion): void {
  const image = ramp();
  console.log(diffuse(image, colors(), options));
  console.log(digest(image));
}

diffused({});
diffused({ strength: 60 });
diffused({ serpentine: false });
const image = ramp();
ordered(image, colors());
console.log(digest(image));
const empty = new Palette("Empty");
const untouched = ramp();
console.log(diffuse(untouched, empty, {}));
ordered(untouched, empty, 10);
console.log(digest(untouched));
