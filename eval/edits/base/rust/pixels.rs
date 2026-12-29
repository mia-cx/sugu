/// Width and height in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size {
    pub width: i32,
    pub height: i32,
}

/// An image as rows of RGBA values from 0 to 255.
#[derive(Clone)]
pub struct Pixels {
    size: Size,
    // Four entries per pixel, row by row.
    channels: Vec<i32>,
}

impl Pixels {
    /// A new image with every pixel set to one RGBA colour.
    pub fn new(size: Size, color: [i32; 4]) -> Self {
        let pixels = (size.width * size.height) as usize;
        let channels = color.map(|c| c.clamp(0, 255)).repeat(pixels);
        Pixels { size, channels }
    }

    pub fn size(&self) -> Size {
        self.size
    }

    /// One channel of one pixel: 0 red, 1 green, 2 blue, 3 alpha. Outside the image it reads the nearest edge.
    pub fn read(&self, x: i32, y: i32, channel: usize) -> i32 {
        let column = x.clamp(0, self.size.width - 1);
        let row = y.clamp(0, self.size.height - 1);
        self.channels[self.offset(column, row) + channel]
    }

    /// Sets one channel, clamped to 0 to 255. Outside the image it does nothing.
    pub fn write(&mut self, x: i32, y: i32, channel: usize, value: i32) {
        if !self.contains(x, y) {
            return;
        }
        let at = self.offset(x, y) + channel;
        self.channels[at] = value.clamp(0, 255);
    }

    /// Reverses red, green and blue. Alpha stays.
    pub fn invert(&mut self) {
        for pixel in self.channels.chunks_exact_mut(4) {
            for channel in &mut pixel[..3] {
                *channel = 255 - *channel;
            }
        }
    }

    /// Copies `source` into this image with its top left corner at `x`, `y`. Parts outside are dropped.
    pub fn paste(&mut self, source: &Pixels, x: i32, y: i32) {
        for row in 0..source.size.height {
            for column in 0..source.size.width {
                if self.contains(x + column, y + row) {
                    let from = source.offset(column, row);
                    let to = self.offset(x + column, y + row);
                    self.channels[to..to + 4].copy_from_slice(&source.channels[from..from + 4]);
                }
            }
        }
    }

    /// How many pixels have each value from 0 to 255 in one channel.
    pub fn histogram(&self, channel: usize) -> Vec<i32> {
        let mut counts = vec![0; 256];
        for pixel in self.channels.chunks_exact(4) {
            counts[pixel[channel] as usize] += 1;
        }
        counts
    }

    fn contains(&self, x: i32, y: i32) -> bool {
        (0..self.size.width).contains(&x) && (0..self.size.height).contains(&y)
    }

    fn offset(&self, x: i32, y: i32) -> usize {
        ((y * self.size.width + x) * 4) as usize
    }
}
