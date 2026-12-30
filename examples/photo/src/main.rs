//! Lets a script open a photo and decide how it is dithered, and writes the result.
//!
//!     cargo run --release -- photo.jpg poster.png
//!     cargo run --release -- photo.jpg poster.png other.sg
//!     cargo run --release -- photo.jpg poster.png --plugin bayer.sg 700
//!
//! A poster script directs the engine. A colour plugin gets one row of pixels at a time.

use std::error::Error;
use std::process::ExitCode;

use sugu::Runtime;

mod picture;
mod plugin;
use picture::{OpenError, Picture};

fn runtime() -> Result<Runtime, sugu::RegisterError> {
    let mut runtime = Runtime::new();
    runtime
        .module("host::image", include_str!("../image.sg"))
        .bind("open", |name: String| Picture::open(&name))
        .bind("width", |picture: &Picture| picture.width as i32)
        .bind("height", |picture: &Picture| picture.height as i32)
        .bind("shrink", Picture::shrink)
        .bind("dither", Picture::dither)
        .register()?;
    // A script may have several pictures of 50 megapixels.
    runtime.set_heap_limit(1 << 30);
    Ok(runtime)
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    const USAGE: &str = "usage: photo INPUT OUTPUT [SCRIPT | --plugin FILE STRENGTH]";
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [input, output, options @ ..] = args.as_slice() else {
        return Err(USAGE.into());
    };
    let picture = match options {
        [] => poster(input, include_str!("../poster.sg"))?,
        [path] if path != "--plugin" => poster(input, &std::fs::read_to_string(path)?)?,
        [flag, path, strength] if flag == "--plugin" => {
            let source = std::fs::read_to_string(path)?;
            let strength = strength.parse()?;
            let mut picture = opened(Picture::open(input), input)?;
            picture.pixels = plugin::apply(&source, &picture.pixels, picture.width, strength)?;
            picture.match_palette();
            picture
        }
        _ => return Err(USAGE.into()),
    };
    picture.save(output)?;
    Ok(())
}

fn poster(input: &str, source: &str) -> Result<Picture, Box<dyn Error>> {
    let mut runtime = runtime()?;
    let script = runtime.compile(source)?;
    let made = runtime.call_as(&script, "poster", (input.to_string(),));
    print!("{}", runtime.take_output());
    opened(made?, input)
}

fn opened(made: Result<Picture, OpenError>, input: &str) -> Result<Picture, Box<dyn Error>> {
    match made {
        Ok(picture) => Ok(picture),
        Err(OpenError::Missing) => Err(format!("there is no `{input}`").into()),
        Err(OpenError::TooLarge) => Err(format!("`{input}` is too large").into()),
        Err(OpenError::NotAnImage) => Err(format!("`{input}` isn't a picture").into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bayer_matches_the_engine_before_palette_matching() {
        use ditherette_wasm::image::{ImageDimensions, ImageView, Rgba8};
        use ditherette_wasm::spec::contract::request::{
            BayerSize, Field, PerturbPolicy, Placement, WorkingSpace,
        };
        use ditherette_wasm::spec::dither::perturb::perturb;

        // Every rank sees every red byte. Alpha varies independently and includes zero.
        let mut pixels = Vec::new();
        for y in 0..8 {
            for x in 0..2048 {
                let k = x / 8;
                pixels.extend([
                    k as u8,
                    (255 - k) as u8,
                    (k + 17 * y) as u8,
                    (x + 31 * y) as u8,
                ]);
            }
        }
        let image =
            ImageView::<Rgba8>::packed(&pixels, ImageDimensions::new(2048, 8).unwrap()).unwrap();
        for strength in [0, 1, 125, 300, 500, 733, 999, 1000] {
            let expected = perturb(
                image,
                PerturbPolicy {
                    field: Field::Bayer {
                        size: BayerSize::Eight,
                    },
                    space: WorkingSpace::Srgb,
                    strength: strength as f32 / 1000.0,
                    placement: Placement::Everywhere {},
                },
            )
            .unwrap();
            let bytes =
                plugin::apply(include_str!("../bayer.sg"), &pixels, 2048, strength).unwrap();
            assert_eq!(bytes.len(), expected.data().len());
            for (at, (got, want)) in bytes.iter().zip(expected.data()).enumerate() {
                assert_eq!(got, want, "strength {strength}, byte {at}");
            }
        }
    }

    #[test]
    fn a_full_width_row_fits_the_plugin_budget() {
        let pixels = [0, 255, 0, 128].repeat(16_384);
        let result = plugin::apply(include_str!("../bayer.sg"), &pixels, 16_384, 0).unwrap();
        assert_eq!(result, pixels);
    }

    fn edit(source: &str, picture: Picture) -> Picture {
        let mut runtime = runtime().unwrap();
        let script = runtime.compile(source).unwrap();
        runtime.call_as(&script, "edit", (picture,)).unwrap()
    }

    const DITHER: &str = "import host::image
fn edit(photo: image::Image) -> image::Image {
    image#dither(&mut photo, strength: 10)
    return move photo
}";

    #[test]
    fn a_tiny_picture_comes_out_with_known_pixels() {
        // Colors of the palette stay, also next to each other.
        let palette = [[0, 0, 0], [255, 255, 255], [255, 0, 0], [0, 0, 255]];
        let pixels: Vec<u8> = palette
            .iter()
            .flat_map(|[r, g, b]| [*r, *g, *b, 255])
            .collect();
        let same = edit(DITHER, Picture::new(2, 2, pixels.clone()));
        assert_eq!(same.pixels, pixels);

        // A gray between two grays becomes a mix of both, and of nothing else.
        let gray = edit(DITHER, Picture::new(16, 16, [96, 96, 96, 255].repeat(256)));
        let count = |level: u8| {
            gray.pixels
                .chunks(4)
                .filter(|p| p[..3] == [level; 3])
                .count()
        };
        let (dark, light) = (count(64), count(128));
        assert_eq!(dark + light, 256);
        assert!((96..=160).contains(&dark), "{dark} dark pixels");
    }

    #[test]
    fn a_script_handles_what_it_cannot_open() {
        let mut runtime = runtime().unwrap();
        let script = runtime.compile(include_str!("../poster.sg")).unwrap();
        // One color, so the file is small.
        let large = std::env::temp_dir().join(format!("large-{}.png", std::process::id()));
        image::GrayImage::new(16_385, 1).save(&large).unwrap();
        let large = large.to_str().unwrap();
        for (name, wanted) in [
            ("nowhere.png", OpenError::Missing),
            ("Cargo.toml", OpenError::NotAnImage),
            (large, OpenError::TooLarge),
        ] {
            let made: Result<Picture, OpenError> = runtime
                .call_as(&script, "poster", (name.to_string(),))
                .unwrap();
            assert!(made.err() == Some(wanted), "{name}");
        }
        std::fs::remove_file(large).unwrap();
    }
}
