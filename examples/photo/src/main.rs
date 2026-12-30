//! Lets a script open a photo and decide how it is dithered, and writes the result.
//!
//!     cargo run --release -- photo.jpg poster.png
//!     cargo run --release -- photo.jpg poster.png other.sg
//!
//! The pixels stay here. The script only holds the picture and says what happens to it.

use std::error::Error;
use std::process::ExitCode;

use sugu::Runtime;

mod picture;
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
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (input, output, script) = match args.as_slice() {
        [input, output] => (input, output, include_str!("../poster.sg").to_string()),
        [input, output, script] => (input, output, std::fs::read_to_string(script)?),
        _ => return Err("give a photo, the PNG to write and, if you like, a script".into()),
    };
    let mut runtime = runtime()?;
    let script = runtime.compile(&script)?;
    let made = runtime.call_as(&script, "poster", (input.clone(),));
    print!("{}", runtime.take_output());
    let made: Result<Picture, OpenError> = made?;
    match made {
        Ok(picture) => picture.save(output)?,
        Err(OpenError::Missing) => return Err(format!("there is no `{input}`").into()),
        Err(OpenError::TooLarge) => return Err(format!("`{input}` is too large").into()),
        Err(OpenError::NotAnImage) => return Err(format!("`{input}` isn't a picture").into()),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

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
