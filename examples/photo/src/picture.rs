//! The app's own picture, and what the Ditherette engine does to it.

use std::io::{Cursor, ErrorKind};

use ditherette_wasm::image::{ImageDimensions, contracts::PaletteEntry};
use ditherette_wasm::prod::contract::failure::Failure;
use ditherette_wasm::prod::contract::request::{
    MAX_MEMORY_LIMIT_BYTES, MAX_OUTPUT_SIDE, MAX_PIXELS, RecipeV1, decode_recipe,
};
use ditherette_wasm::prod::pipeline::process::ProcessRequest;
use ditherette_wasm::prod::pipeline::processor::{
    Boundary, InputBoundary, Processor, ResizeRequest,
};
use ditherette_wasm::prod::pipeline::quantize::{IndexedMetadataRef, QuantizeBoundary};
use image::ImageReader;
use sugu::{HostKind, HostType};

pub struct Picture {
    pub width: u32,
    pub height: u32,
    /// Red, green, blue and opacity of each pixel, row by row.
    pub pixels: Vec<u8>,
}

impl HostType for Picture {
    const KIND: HostKind<Self> = HostKind::owned("Image", |picture| picture.pixels.capacity());
}

#[derive(Clone, Copy, PartialEq)]
pub enum OpenError {
    Missing,
    NotAnImage,
    TooLarge,
}

impl HostType for OpenError {
    const KIND: HostKind<Self> = HostKind::cases(
        "OpenError",
        &[
            ("Missing", Self::Missing),
            ("NotAnImage", Self::NotAnImage),
            ("TooLarge", Self::TooLarge),
        ],
    );
}

/// Black, white, three grays between them, and strong and dark colors.
const PALETTE: [[u8; 3]; 16] = [
    [0, 0, 0],
    [64, 64, 64],
    [128, 128, 128],
    [192, 192, 192],
    [255, 255, 255],
    [255, 0, 0],
    [128, 0, 0],
    [255, 128, 0],
    [255, 224, 0],
    [0, 160, 0],
    [0, 80, 0],
    [0, 176, 224],
    [0, 0, 255],
    [0, 0, 112],
    [144, 0, 176],
    [255, 160, 176],
];

impl Picture {
    pub fn new(width: u32, height: u32, pixels: Vec<u8>) -> Self {
        assert_eq!(pixels.len(), width as usize * height as usize * 4);
        Self {
            width,
            height,
            pixels,
        }
    }

    pub fn open(name: &str) -> Result<Self, OpenError> {
        let bytes = std::fs::read(name).map_err(|error| match error.kind() {
            ErrorKind::NotFound => OpenError::Missing,
            _ => OpenError::NotAnImage,
        })?;
        // The size comes first, so a picture that is too large takes no memory.
        let reader = || ImageReader::new(Cursor::new(&bytes)).with_guessed_format();
        let size = reader()
            .ok()
            .and_then(|reader| reader.into_dimensions().ok());
        let (width, height) = size.ok_or(OpenError::NotAnImage)?;
        let pixels = u64::from(width) * u64::from(height);
        if width.max(height) > MAX_OUTPUT_SIDE || pixels > MAX_PIXELS {
            return Err(OpenError::TooLarge);
        }
        let image = image::load_from_memory(&bytes).map_err(|_| OpenError::NotAnImage)?;
        let image = image.into_rgba8();
        Ok(Self::new(image.width(), image.height(), image.into_raw()))
    }

    pub fn save(&self, name: &str) -> image::ImageResult<()> {
        let color = image::ColorType::Rgba8;
        let png = image::ImageFormat::Png;
        image::save_buffer_with_format(name, &self.pixels, self.width, self.height, color, png)
    }

    /// Down to this width, with the engine's area filter. Never larger.
    pub fn shrink(&mut self, width: i32) {
        let width = width.max(1) as u32;
        if width >= self.width {
            return;
        }
        let height = u64::from(self.height) * u64::from(width) / u64::from(self.width);
        let request = ResizeRequest {
            source_width: self.width,
            source_height: self.height,
            output: recipe(width, height.max(1) as u32, r#"{"family":"none"}"#).output,
        };
        *self = engine()
            .resize(request, &mut Pixels(&self.pixels))
            .unwrap_or_else(failed);
    }

    /// Down to the palette, with the engine's error diffusion.
    pub fn dither(&mut self, strength: i32) {
        let strength = strength.clamp(0, 10) as f32 / 10.0;
        let dither = format!(
            r#"{{"family":"diffusion","kernel":"floyd-steinberg","strength":{strength:?},
                "placement":{{"mode":"everywhere"}},"serpentine":true,"feedback":"srgb-bytes"}}"#
        );
        self.quantize(&dither);
    }

    /// The plugin already applied the pattern. Match the fixed palette once.
    pub fn match_palette(&mut self) {
        self.quantize(r#"{"family":"none"}"#);
    }

    fn quantize(&mut self, dither: &str) {
        let request = ProcessRequest {
            source_width: self.width,
            source_height: self.height,
            palette: &PALETTE.map(|rgb| PaletteEntry::Color { rgb }),
            recipe: recipe(self.width, self.height, dither),
        };
        *self = engine()
            .process(request, &mut Pixels(&self.pixels))
            .unwrap_or_else(failed);
    }
}

fn engine() -> Processor {
    Processor::new(MAX_MEMORY_LIMIT_BYTES, 4096).unwrap_or_else(failed)
}

/// `open` checks the size, and the settings are always valid, so only a mistake in this app gets here.
fn failed<T>(failure: Failure) -> T {
    panic!("the engine refused: {failure:?}")
}

fn recipe(width: u32, height: u32, dither: &str) -> RecipeV1 {
    let recipe = format!(
        r#"{{"version":1,"output":{{"width":{width},"height":{height},"resize":{{"algorithm":"area"}}}},
            "alpha":{{"mode":"matte","rgb":[255,255,255]}},"match":"oklab-euclidean","dither":{dither}}}"#
    );
    decode_recipe(&recipe).unwrap_or_else(|_| panic!("the engine doesn't know this recipe"))
}

/// Lends the engine the pixels of a picture and builds the next one from what it gives.
struct Pixels<'a>(&'a [u8]);

impl InputBoundary for Pixels<'_> {
    fn input_len(&mut self) -> Result<usize, Failure> {
        Ok(self.0.len())
    }
    fn copy_input(&mut self, destination: &mut [u8]) -> Result<(), Failure> {
        destination.copy_from_slice(self.0);
        Ok(())
    }
}

impl Boundary for Pixels<'_> {
    type Output = Picture;
    fn complete(&mut self, pixels: &[u8], size: ImageDimensions) -> Result<Picture, Failure> {
        Ok(Picture::new(size.width(), size.height(), pixels.to_vec()))
    }
}

impl QuantizeBoundary for Pixels<'_> {
    type Output = Picture;
    fn complete(
        &mut self,
        indices: &[u8],
        size: ImageDimensions,
        _: IndexedMetadataRef<'_>,
    ) -> Result<Picture, Failure> {
        let color = |index: &u8| {
            let [r, g, b] = PALETTE[usize::from(*index)];
            [r, g, b, 255]
        };
        let pixels = indices.iter().flat_map(color).collect();
        Ok(Picture::new(size.width(), size.height(), pixels))
    }
}
