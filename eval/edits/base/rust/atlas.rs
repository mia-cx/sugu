use crate::pixels::{Pixels, Size};

/// Where one tile ended up on a sheet.
#[derive(Clone, Debug)]
pub struct Region {
    pub tag: String,
    pub x: i32,
    pub y: i32,
    pub size: Size,
}

/// A sheet that is being filled, from left to right in shelves. `seal` finishes it.
pub struct Atlas {
    image: Pixels,
    regions: Vec<Region>,
    gap: i32,
    x: i32,
    y: i32,
    shelf: i32,
}

/// A finished sheet.
pub struct Sheet {
    image: Pixels,
    regions: Vec<Region>,
}

impl Atlas {
    /// Starts an empty, transparent sheet. `gap` is the space kept between neighbouring tiles.
    pub fn open(size: Size, gap: i32) -> Self {
        Atlas { image: Pixels::new(size, [0; 4]), regions: vec![], gap, x: 0, y: 0, shelf: 0 }
    }

    /// Copies a tile to the next free spot, on a new shelf when the current one is full.
    /// Returns false and changes nothing when the tile does not fit.
    pub fn place(&mut self, tile: &Pixels, tag: &str) -> bool {
        let (size, sheet) = (tile.size(), self.image.size());
        let wraps = self.x + size.width > sheet.width;
        let x = if wraps { 0 } else { self.x };
        let y = if wraps { self.y + self.shelf + self.gap } else { self.y };
        let shelf = if wraps { 0 } else { self.shelf };
        if size.width > sheet.width || y + size.height > sheet.height {
            return false;
        }
        self.image.paste(tile, x, y);
        self.regions.push(Region { tag: tag.into(), x, y, size });
        self.x = x + size.width + self.gap;
        self.y = y;
        self.shelf = shelf.max(size.height);
        true
    }

    /// Finishes the sheet and cuts off the unused rows at the bottom.
    pub fn seal(self) -> Sheet {
        let height = (self.y + self.shelf).max(1);
        let mut image = Pixels::new(Size { width: self.image.size().width, height }, [0; 4]);
        image.paste(&self.image, 0, 0);
        Sheet { image, regions: self.regions }
    }
}

impl Sheet {
    /// Calls `visit` with every region, in the order the tiles were placed.
    pub fn each_region(&self, visit: impl FnMut(&Region)) {
        self.regions.iter().for_each(visit);
    }

    /// Gives up the sheet and keeps its image.
    pub fn into_image(self) -> Pixels {
        self.image
    }
}
