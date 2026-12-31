//! Lets a script open a photo and decide how it is dithered, and writes the result.
//!
//!     cargo run --release -- photo.jpg poster.png
//!     cargo run --release -- photo.jpg poster.png other.sg
//!     cargo run --release -- photo.jpg poster.png --plugin bayer.sg 700
//!     cargo run --release -- photo.jpg poster.png --half half.sg --plugin bayer.sg 700
//!
//! A poster script directs the engine. A colour plugin gets one row of pixels at a time.

use std::error::Error;
use std::process::ExitCode;

use sugu::Runtime;

mod picture;
mod plugin;
use picture::{OpenError, Picture};
use plugin::{Plugin, Run};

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
    const USAGE: &str = "usage: photo INPUT OUTPUT [SCRIPT | [--half FILE]... --plugin FILE STRENGTH [--interpret]]";
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [input, output, options @ ..] = args.as_slice() else {
        return Err(USAGE.into());
    };
    // To compare, or for a plugin from somebody you don't know.
    let (options, run) = match options {
        [options @ .., last] if last == "--interpret" => (options, Run::Interpreted),
        _ => (options, Run::Generated),
    };
    let picture = match options {
        [] => poster(input, include_str!("../poster.sg"))?,
        [path] if !path.starts_with("--") => poster(input, &std::fs::read_to_string(path)?)?,
        [halves @ .., flag, path, strength]
            if flag == "--plugin"
                && halves.len() % 2 == 0
                && halves.chunks(2).all(|half| half[0] == "--half") =>
        {
            let strength = strength.parse()?;
            let source = std::fs::read_to_string(path)?;
            let mut picture = opened(Picture::open(input), input)?;
            for half in halves.chunks(2) {
                let half = std::fs::read_to_string(&half[1])?;
                let (width, height, pixels) =
                    Plugin::new(&half, "shrink", run)?.shrink(&picture.pixels, picture.width)?;
                picture = Picture::new(width, height, pixels);
            }
            picture.pixels = Plugin::new(&source, "apply", run)?.apply(
                &picture.pixels,
                picture.width,
                strength,
            )?;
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

    /// Runs the plugin both ways, which must agree also when it fails.
    fn apply(source: &str, pixels: &[u8], width: u32, strength: i32) -> Result<Vec<u8>, String> {
        let [slow, fast] = [Run::Interpreted, Run::Generated].map(|run| {
            let mut plugin = Plugin::new(source, "apply", run).map_err(|e| e.to_string())?;
            plugin
                .apply(pixels, width, strength)
                .map_err(|e| e.to_string())
        });
        assert!(slow == fast, "the two ways differ");
        fast
    }

    type Shrunk = (u32, u32, Vec<u8>);

    fn shrink(source: &str, pixels: &[u8], width: u32) -> Result<Shrunk, String> {
        let [slow, fast] = [Run::Interpreted, Run::Generated].map(|run| {
            let mut plugin = Plugin::new(source, "shrink", run).map_err(|e| e.to_string())?;
            plugin.shrink(pixels, width).map_err(|e| e.to_string())
        });
        assert!(slow == fast, "the two ways differ");
        fast
    }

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
            let bytes = apply(include_str!("../bayer.sg"), &pixels, 2048, strength).unwrap();
            assert_eq!(bytes.len(), expected.data().len());
            for (at, (got, want)) in bytes.iter().zip(expected.data()).enumerate() {
                assert_eq!(got, want, "strength {strength}, byte {at}");
            }
        }
    }

    /// Bytes that repeat only after a long while.
    fn noise(count: usize) -> Vec<u8> {
        let mut state = 7_u32;
        let next = |_| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 24) as u8
        };
        (0..count).map(next).collect()
    }

    #[test]
    fn half_the_size_of_an_opaque_picture_matches_the_engine() {
        for (width, height) in [(2, 2), (64, 32), (1024, 256)] {
            let mut pixels = noise(width as usize * height as usize * 4);
            pixels.chunks_exact_mut(4).for_each(|pixel| pixel[3] = 255);
            let mut expected = Picture::new(width, height, pixels.clone());
            expected.shrink(width as i32 / 2);
            let got = shrink(include_str!("../half.sg"), &pixels, width).unwrap();
            assert_eq!((got.0, got.1), (expected.width, expected.height));
            assert_eq!(got.2, expected.pixels);
        }
    }

    #[test]
    fn half_the_size_of_a_transparent_picture_matches_the_engine() {
        use ditherette_wasm::spec::contract::request::{
            Output, ResizePolicy, ResizeRequest, Source,
        };
        use ditherette_wasm::spec::coverage::resize::resize;

        let (width, height) = (512, 256);
        let mut pixels = noise(width as usize * height as usize * 4);
        // Many hidden and barely visible pixels, where the rounding matters most.
        for (at, pixel) in pixels.chunks_exact_mut(4).enumerate() {
            pixel[3] = match at / 2 % 4 {
                0 => 0,
                1 => pixel[3] % 3,
                2 => 255,
                _ => pixel[3],
            };
        }
        let source = Source {
            width,
            height,
            data: &pixels,
        };
        let expected = resize(ResizeRequest {
            version: 1,
            source,
            output: Output {
                width: width / 2,
                height: height / 2,
                resize: ResizePolicy::Area {},
            },
        })
        .unwrap();
        let got = shrink(include_str!("../half.sg"), &pixels, width).unwrap();
        assert_eq!((got.0, got.1), (width / 2, height / 2));
        // The engine rounds its products of colour and alpha to 32 bits. So where the exact
        // average lies in the middle between two bytes, it can take the lower one.
        let mut ties = 0;
        let stride = width as usize * 4;
        for (at, (got, want)) in got.2.iter().zip(expected.data()).enumerate() {
            if got == want {
                continue;
            }
            let (pixel, channel) = (at / 4, at % 4);
            assert_ne!(channel, 3, "alpha of pixel {pixel}: {got} for {want}");
            let (x, y) = (pixel % (stride / 8), pixel / (stride / 8));
            let four = [0, 4, stride, stride + 4].map(|part| y * 2 * stride + x * 8 + part);
            let all: u32 = four.iter().map(|&at| u32::from(pixels[at + 3])).sum();
            let color = |&at: &usize| u32::from(pixels[at + channel]) * u32::from(pixels[at + 3]);
            let sum: u32 = four.iter().map(color).sum();
            assert_eq!(
                2 * sum,
                (2 * u32::from(*want) + 1) * all,
                "pixel {pixel}: {got} for {want}"
            );
            assert_eq!(*got, want + 1);
            ties += 1;
        }
        assert!(ties < got.2.len() / 50, "{ties} ties");
    }

    #[test]
    fn hidden_colours_never_show_at_an_edge() {
        let half =
            |pixels: &[u8], width| shrink(include_str!("../half.sg"), pixels, width).unwrap();
        // Red beside green that nobody can see: half as opaque, and still red.
        let (red, hidden) = ([200, 0, 0, 255], [0, 255, 0, 0]);
        let mixed = [red, hidden, red, hidden].concat();
        assert_eq!(half(&mixed, 2), (1, 1, vec![200, 0, 0, 128]));
        // Weighted by 1 to 3: (100 * 60 + 20 * 180) / 240.
        let soft = [[100, 0, 0, 60], [20, 0, 0, 180]].concat();
        assert_eq!(half(&soft, 2), (1, 1, vec![40, 0, 0, 120]));
        // An alpha that rounds to nothing keeps no colour.
        let almost = [[9, 9, 9, 1], hidden, hidden, hidden].concat();
        assert_eq!(half(&almost, 2), (1, 1, vec![0; 4]));
    }

    #[test]
    fn odd_sizes_repeat_the_last_row_and_column() {
        let gray = |v: u8| [v, v, v, 255];
        let pixels = [10, 20, 30, 50, 60, 70, 90, 100, 110].map(gray).concat();
        let half = shrink(include_str!("../half.sg"), &pixels, 3).unwrap();
        assert_eq!(half, (2, 2, [35, 50, 95, 110].map(gray).concat()));
        let one = shrink(include_str!("../half.sg"), &gray(9), 1).unwrap();
        assert_eq!(one, (1, 1, gray(9).to_vec()));
    }

    #[test]
    fn rows_for_half_the_size_fit_the_budget_and_must_agree() {
        let pixels = [7, 255, 0, 128].repeat(16_384 * 2);
        let half = shrink(include_str!("../half.sg"), &pixels, 16_384).unwrap();
        assert_eq!(half, (8_192, 1, [7, 255, 0, 128].repeat(8_192)));
        let bad = |body: &str| {
            let source = format!(
                "fn shrink(top: Array<Int>, bottom: Array<Int>) -> Array<Int> {{ {body} }}"
            );
            let pixels: Vec<u8> = (0..32).collect();
            shrink(&source, &pixels, 2).unwrap_err().to_string()
        };
        assert_eq!(bad("return []"), "the first row has 0 channels");
        assert_eq!(bad("return [1, 2, 3]"), "the first row has 3 channels");
        assert_eq!(
            bad("if top[0] == 0 { return [1, 2, 3, 4] }\nreturn move top"),
            "row 1 has 8 channels, expected 4"
        );
        assert_eq!(
            bad("return [0, 0, 0, 256]"),
            "row 0 has a channel outside 0 to 255"
        );
        assert!(bad("while true {}\nreturn []").contains("out of fuel"));
    }

    #[test]
    fn a_full_width_row_fits_the_plugin_budget() {
        let pixels = [0, 255, 0, 128].repeat(16_384);
        let result = apply(include_str!("../bayer.sg"), &pixels, 16_384, 0).unwrap();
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
