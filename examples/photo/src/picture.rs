//! The app's own picture, and what the Ditherette engine does to it.

use std::error::Error;
use std::fs::{self, File, Permissions};
use std::io::{BufWriter, Cursor, ErrorKind};
use std::path::{Path, PathBuf};
use std::time::Instant;

use ditherette_wasm::image::{ImageDimensions, contracts::PaletteEntry};
use ditherette_wasm::prod::contract::error::ErrorCode;
use ditherette_wasm::prod::contract::failure::{ErrorPath, Failure};
use ditherette_wasm::prod::contract::lifecycle::Progress;
use ditherette_wasm::prod::contract::request::{
    MAX_MEMORY_LIMIT_BYTES, MAX_OUTPUT_SIDE, MAX_PIXELS, RecipeV1, decode_recipe,
};
use ditherette_wasm::prod::pipeline::process::ProcessRequest;
use ditherette_wasm::prod::pipeline::processor::{
    Boundary, InputBoundary, Processor, ResizeRequest,
};
use ditherette_wasm::prod::pipeline::progress::Callback;
use ditherette_wasm::prod::pipeline::quantize::{IndexedMetadataRef, QuantizeBoundary};
use image::codecs::png::PngEncoder;
use image::{ExtendedColorType, ImageEncoder, ImageReader};
use sugu::{HostKind, HostType};

use crate::stop::{Cancelled, Stop};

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

    /// Writes a draft beside the file and puts it in place at the end. Until then, whatever goes
    /// wrong leaves an earlier picture alone.
    pub fn save(&self, name: &str, stop: &Stop) -> Result<(), Box<dyn Error>> {
        stop.check()?;
        // A symbolic link stays, and so do the permissions of an earlier picture.
        let (target, permissions) = match fs::metadata(name) {
            Ok(earlier) if !earlier.is_file() => {
                return Err(format!("`{name}` isn't a file").into());
            }
            Ok(earlier) => {
                File::options().write(true).open(name)?;
                (fs::canonicalize(name)?, Some(earlier.permissions()))
            }
            Err(_) if fs::symlink_metadata(name).is_ok() => {
                return Err(format!("`{name}` is a link that leads nowhere").into());
            }
            Err(error) if error.kind() == ErrorKind::NotFound => (PathBuf::from(name), None),
            Err(error) => return Err(error.into()),
        };
        let (mut draft, file) = Draft::beside(&target, permissions)?;
        let mut file = BufWriter::new(file);
        let (width, height) = (self.width, self.height);
        PngEncoder::new(&mut file).write_image(
            &self.pixels,
            width,
            height,
            ExtendedColorType::Rgba8,
        )?;
        let file = file.into_inner()?;
        file.sync_all()?;
        stop.commit()?;
        fs::rename(&draft.0, target)?;
        // Nothing to clean up anymore.
        draft.0.clear();
        Ok(())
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
            .resize(request, &mut Pixels::of(self, None))
            .unwrap_or_else(failed);
    }

    /// Down to the palette, with the engine's error diffusion.
    pub fn dither(&mut self, strength: i32) {
        let strength = strength.clamp(0, 10) as f32 / 10.0;
        let dither = format!(
            r#"{{"family":"diffusion","kernel":"floyd-steinberg","strength":{strength:?},
                "placement":{{"mode":"everywhere"}},"serpentine":true,"feedback":"srgb-bytes"}}"#
        );
        self.quantize(&dither, None)
            .expect("nobody can cancel this");
    }

    /// The plugin already applied the pattern. Match the fixed palette once.
    pub fn match_palette(&mut self, stop: &Stop) -> Result<(), Cancelled> {
        self.quantize(r#"{"family":"none"}"#, Some(stop))
    }

    fn quantize(&mut self, dither: &str, stop: Option<&Stop>) -> Result<(), Cancelled> {
        let request = ProcessRequest {
            source_width: self.width,
            source_height: self.height,
            palette: &PALETTE.map(|rgb| PaletteEntry::Color { rgb }),
            recipe: recipe(self.width, self.height, dither),
        };
        *self = match engine().process(request, &mut Pixels::of(self, stop)) {
            Err(CANCELLED) => return Err(Cancelled),
            made => made.unwrap_or_else(failed),
        };
        Ok(())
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

/// A file that goes away unless it got its real name.
pub struct Draft(pub PathBuf);

impl Draft {
    /// The file is as private as the earlier picture from the start, before it holds anything.
    pub fn beside(
        target: &Path,
        permissions: Option<Permissions>,
    ) -> Result<(Self, File), Box<dyn Error>> {
        let taken = target.file_name().ok_or("give the output a file name")?;
        let mut name = format!(".photo-{}.part", std::process::id());
        // Another length is another name, also where upper and lower case are the same.
        if name.len() == taken.len() {
            name.push('1');
        }
        let path = target.with_file_name(name);
        let mut options = File::options();
        options.write(true).create_new(true);
        #[cfg(unix)]
        if let Some(permissions) = &permissions {
            use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
            options.mode(permissions.mode());
        }
        let file = options.open(&path)?;
        let draft = Self(path);
        // Creating it can leave some out, never add any.
        if let Some(permissions) = permissions {
            file.set_permissions(permissions)?;
        }
        Ok((draft, file))
    }
}

impl Drop for Draft {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Lends the engine the pixels of a picture and builds the next one from what it gives.
struct Pixels<'a> {
    pixels: &'a [u8],
    stop: Option<&'a Stop>,
    start: Instant,
}

impl<'a> Pixels<'a> {
    fn of(picture: &'a Picture, stop: Option<&'a Stop>) -> Self {
        let (pixels, start) = (&picture.pixels[..], Instant::now());
        Self {
            pixels,
            stop,
            start,
        }
    }
}

const CANCELLED: Failure = Failure::new(ErrorCode::Callback, ErrorPath::OnProgress);

/// The engine reads the clock before every report, also before those that it then leaves out.
impl Callback for Pixels<'_> {
    fn now_ms(&mut self) -> Result<u64, Failure> {
        if let Some(stop) = self.stop {
            stop.check().map_err(|_| CANCELLED)?;
        }
        Ok(self.start.elapsed().as_millis() as u64)
    }
    fn report(&mut self, _: Progress) -> Result<(), ()> {
        Ok(())
    }
}

impl InputBoundary for Pixels<'_> {
    fn progress(&mut self) -> Option<&mut dyn Callback> {
        self.stop.is_some().then_some(self as &mut dyn Callback)
    }
    fn input_len(&mut self) -> Result<usize, Failure> {
        Ok(self.pixels.len())
    }
    fn copy_input(&mut self, destination: &mut [u8]) -> Result<(), Failure> {
        destination.copy_from_slice(self.pixels);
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
