//! Lets a script open a photo and decide how it is dithered, and writes the result.
//!
//!     cargo run --release -- photo.jpg poster.png
//!     cargo run --release -- photo.jpg poster.png other.sg
//!     cargo run --release -- photo.jpg poster.png --plugin bayer.sg 700
//!     cargo run --release -- photo.jpg poster.png --half half.sg --plugin bayer.sg 700
//!     cargo run --release -- photo.jpg poster.png --plugin bayer.sg 700 --watch
//!
//! A poster script directs the engine. A colour plugin gets one row of pixels at a time.
//! Ctrl-C cancels. The output changes only when everything went well.

use std::error::Error;
use std::io::ErrorKind;
use std::process::ExitCode;
use std::sync::Arc;

use sugu::Runtime;

mod picture;
mod plugin;
mod stop;
mod watch;
use picture::{OpenError, Picture};
use plugin::{Plugin, Run};
use stop::{Cancelled, Stop};
use watch::watch;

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
    let stop = Arc::new(Stop::default());
    let handler = stop.clone();
    ctrlc::set_handler(move || handler.cancel()).expect("nothing else handles Ctrl-C");
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args, &stop) {
        Ok(()) => ExitCode::SUCCESS,
        // What shells report for a program that Ctrl-C ended.
        Err(error) if error.is::<Cancelled>() => {
            eprintln!("{error}");
            ExitCode::from(130)
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

const USAGE: &str = "usage: photo INPUT OUTPUT [SCRIPT | [--half FILE]... --plugin FILE STRENGTH [--interpret] [--watch]]";

fn run(args: &[String], stop: &Stop) -> Result<(), Box<dyn Error>> {
    let [input, output, options @ ..] = args else {
        return Err(USAGE.into());
    };
    let (options, follow) = without(options, "--watch");
    // To compare, or for a plugin from somebody you don't know.
    let (options, interpret) = without(options, "--interpret");
    let run = match interpret {
        true => Run::Interpreted,
        false => Run::Generated,
    };
    let (halves, plugin, strength) = match options {
        [] if !follow => {
            return poster(input, include_str!("../poster.sg"))?.save(output, stop);
        }
        [path] if !follow && !path.starts_with("--") => {
            return poster(input, &std::fs::read_to_string(path)?)?.save(output, stop);
        }
        [halves @ .., flag, path, strength]
            if flag == "--plugin"
                && halves.len() % 2 == 0
                && halves.chunks(2).all(|half| half[0] == "--half") =>
        {
            (halves, path, strength.parse()?)
        }
        _ => return Err(USAGE.into()),
    };
    // The plugin that changes the colours comes last.
    let files: Vec<&String> = halves.iter().skip(1).step_by(2).chain([plugin]).collect();
    let read = || {
        let read = |file: &&String| {
            std::fs::read_to_string(file)
                .map_err(|error| (error.kind(), format!("{file}: {error}")))
        };
        files.iter().map(read).collect::<Result<Vec<_>, _>>()
    };
    let first = read().map_err(|(_, message)| message)?;
    let photo = opened(Picture::open(input), input)?;
    let work = |sources: &[String], stop: &Stop| {
        changed(&photo, &files, sources, strength, run, stop)?.save(output, stop)
    };
    if !follow {
        return work(&first, stop);
    }
    eprintln!("watching {files:?}, Ctrl-C ends it");
    // A file may be missing for a moment while an editor replaces it. Anything else is a failure to tell.
    let read = || match read() {
        Err((ErrorKind::NotFound, _)) => None,
        read => Some(read.map_err(|(_, message)| message)),
    };
    let job = |sources: &Result<Vec<String>, String>, stop: &_| {
        let sources = sources.as_ref().map_err(String::clone)?;
        work(sources, stop).map_err(|error| error.to_string())
    };
    watch(stop, read, job, |ended| match ended {
        Ok(()) => eprintln!("made {output}"),
        Err(error) => eprintln!("{error}\n{output} stays as it was"),
    })?;
    Ok(())
}

/// The options without this one, which may only come last, and whether it was there.
fn without<'a>(options: &'a [String], flag: &str) -> (&'a [String], bool) {
    match options {
        [options @ .., last] if last == flag => (options, true),
        _ => (options, false),
    }
}

/// What the plugins make of the photo. The last one changes the colours, and those before it halve the size.
fn changed(
    photo: &Picture,
    files: &[&String],
    sources: &[String],
    strength: i32,
    run: Run,
    stop: &Stop,
) -> Result<Picture, Box<dyn Error>> {
    let last = sources.len() - 1;
    let plugin = |at: usize, entry| {
        let made = Plugin::new(&sources[at], entry, run);
        made.map_err(|error| format!("{}:{error}", files[at]))
    };
    // Which plugin it was. A cancel is nobody's mistake.
    let named = |at: usize, error: Box<dyn Error>| match error.is::<Cancelled>() {
        true => error,
        false => format!("{}: {error}", files[at]).into(),
    };
    let go_on = || Ok(stop.check()?);
    let mut smaller = None;
    for half in 0..last {
        let Picture { width, pixels, .. } = smaller.as_ref().unwrap_or(photo);
        let made = plugin(half, "shrink")?.shrink(pixels, *width, go_on);
        let (width, height, pixels) = made.map_err(|error| named(half, error))?;
        smaller = Some(Picture::new(width, height, pixels));
    }
    let from = smaller.as_ref().unwrap_or(photo);
    let made = plugin(last, "apply")?.apply(&from.pixels, from.width, strength, go_on);
    let pixels = made.map_err(|error| named(last, error))?;
    let mut picture = Picture::new(from.width, from.height, pixels);
    picture.match_palette(stop)?;
    Ok(picture)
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
                .apply(pixels, width, strength, || Ok(()))
                .map_err(|e| e.to_string())
        });
        assert!(slow == fast, "the two ways differ");
        fast
    }

    type Shrunk = (u32, u32, Vec<u8>);

    fn shrink(source: &str, pixels: &[u8], width: u32) -> Result<Shrunk, String> {
        let [slow, fast] = [Run::Interpreted, Run::Generated].map(|run| {
            let mut plugin = Plugin::new(source, "shrink", run).map_err(|e| e.to_string())?;
            plugin
                .shrink(pixels, width, || Ok(()))
                .map_err(|e| e.to_string())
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

    /// A folder with a small photo and both plugins. Gone at the end.
    struct Folder(std::path::PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let folder = std::env::temp_dir().join(format!("{name}-{}", std::process::id()));
            std::fs::create_dir(&folder).unwrap();
            let folder = Self(folder);
            let pixels = noise(10 * 6 * 4);
            let photo = image::RgbaImage::from_raw(10, 6, pixels).unwrap();
            photo.save(folder.path("in.png")).unwrap();
            std::fs::write(folder.path("half.sg"), include_str!("../half.sg")).unwrap();
            std::fs::write(folder.path("bayer.sg"), include_str!("../bayer.sg")).unwrap();
            folder
        }

        fn path(&self, name: &str) -> String {
            self.0.join(name).to_str().unwrap().to_string()
        }

        fn names(&self) -> Vec<String> {
            let entries = std::fs::read_dir(&self.0).unwrap();
            let mut names: Vec<_> = entries
                .map(|entry| entry.unwrap().file_name().into_string().unwrap())
                .collect();
            names.sort();
            names
        }

        fn run(&self, output: &str, more: &[&str], stop: &Stop) -> Result<(), Box<dyn Error>> {
            let [input, output, half, bayer] =
                ["in.png", output, "half.sg", "bayer.sg"].map(|name| self.path(name));
            let mut args = vec![input, output, "--half".into(), half];
            args.extend(["--plugin".into(), bayer, "700".into()]);
            args.extend(more.iter().map(|arg| arg.to_string()));
            super::run(&args, stop)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).unwrap();
        }
    }

    #[test]
    fn a_cancelled_job_leaves_no_trace_wherever_it_stops() {
        let folder = Folder::new("photo-stops");
        let whole = Stop::default();
        folder.run("whole.png", &[], &whole).unwrap();
        let expected = std::fs::read(folder.path("whole.png")).unwrap();
        let places = whole.asked.into_inner();
        let engine = Stop::default();
        let mut half = Picture::new(5, 3, vec![0; 5 * 3 * 4]);
        half.match_palette(&engine).unwrap();
        let engine = engine.asked.into_inner();
        assert!(engine > 0);
        // Three pairs, three rows, the engine, and both ends of saving.
        assert_eq!(places, 3 + 3 + engine + 2);

        std::fs::write(folder.path("earlier.png"), "earlier").unwrap();
        let names = folder.names();
        for more in [&[][..], &["--interpret"]] {
            for place in 0..places {
                for output in ["earlier.png", "new.png"] {
                    let mut stop = Stop::default();
                    stop.cancel_at = Some(place);
                    let error = folder.run(output, more, &stop).unwrap_err();
                    assert!(error.is::<Cancelled>(), "{place}: {error}");
                    assert_eq!(stop.asked.into_inner(), place + 1);
                    assert_eq!(folder.names(), names, "{place}");
                }
                let earlier = std::fs::read(folder.path("earlier.png")).unwrap();
                assert_eq!(earlier, b"earlier", "{place}");
            }
            folder.run("earlier.png", more, &Stop::default()).unwrap();
            assert!(std::fs::read(folder.path("earlier.png")).unwrap() == expected);
            std::fs::write(folder.path("earlier.png"), "earlier").unwrap();
        }
    }

    #[test]
    fn a_failure_names_its_plugin() {
        let folder = Folder::new("photo-blame");
        let (shrink, apply) = (
            "fn shrink(top: Array<Int>, bottom: Array<Int>) -> Array<Int>",
            "fn apply(row: Array<Int>, y: Int, strength: Int) -> Array<Int>",
        );
        for (file, source, reason) in [
            (
                "half.sg",
                format!("{shrink} {{ return [1 / 0] }}"),
                ": panic: division by zero",
            ),
            (
                "half.sg",
                format!("{shrink} {{ return [] }}"),
                ": the first row has 0 channels",
            ),
            ("half.sg", format!("{shrink} {{ return }}"), ":1:"),
            (
                "bayer.sg",
                format!("{apply} {{ return [] }}"),
                ": row 0 has 0 channels",
            ),
            (
                "bayer.sg",
                "fn other() {}".to_string(),
                ": the script has no function",
            ),
        ] {
            let before = std::fs::read(folder.path(file)).unwrap();
            std::fs::write(folder.path(file), source).unwrap();
            for more in [&[][..], &["--interpret"]] {
                let error = folder.run("out.png", more, &Stop::default()).unwrap_err();
                let wanted = format!("{}{reason}", folder.path(file));
                assert!(error.to_string().starts_with(&wanted), "{wanted}: {error}");
            }
            std::fs::write(folder.path(file), before).unwrap();
        }
    }

    #[test]
    fn a_job_ends_only_once() {
        let stop = Stop::default();
        stop.commit().unwrap();
        stop.cancel();
        assert!(stop.check().is_ok(), "too late to cancel");
        let stop = Stop::default();
        stop.cancel();
        assert!(stop.check().is_err() && stop.commit().is_err());
        assert!(stop.next().is_err(), "quitting stays");

        // A newer job takes over, but not from a job that is done.
        let stop = Stop::default();
        stop.replace();
        assert!(stop.commit().is_err() && stop.next().is_ok());
        stop.commit().unwrap();
        stop.replace();
        stop.cancel();
        assert!(stop.check().is_ok() && stop.next().is_err());
    }

    #[test]
    fn an_output_that_cannot_be_replaced_stays() {
        let folder = Folder::new("photo-outputs");
        let names = folder.names();
        for output in ["nowhere/new.png", ".", "in.png/new.png"] {
            let error = folder.run(output, &[], &Stop::default()).unwrap_err();
            assert!(!error.is::<Cancelled>(), "{output}: {error}");
            assert_eq!(folder.names(), names, "{output}");

            // An earlier cancel counts first, without a look at the output.
            let (picture, stop) = (Picture::new(1, 1, vec![0; 4]), Stop::default());
            stop.cancel();
            let error = picture.save(&folder.path(output), &stop).unwrap_err();
            assert!(error.is::<Cancelled>(), "{output}: {error}");
        }
    }

    #[test]
    fn a_name_as_long_as_the_system_allows_works() {
        let folder = Folder::new("photo-names");
        let long = format!("{}.png", "n".repeat(251));
        folder.run(&long, &[], &Stop::default()).unwrap();
        assert!(image::open(folder.path(&long)).is_ok());
    }

    #[test]
    fn a_draft_never_has_the_name_of_the_output() {
        let folder = Folder::new("photo-drafts");
        let usual = format!(".photo-{}.part", std::process::id());
        for output in [usual.clone(), usual.to_uppercase()] {
            let target = folder.path(&output);
            let (draft, _file) = picture::Draft::beside(target.as_ref(), None).unwrap();
            let name = draft.0.file_name().unwrap().to_str().unwrap();
            assert!(!name.eq_ignore_ascii_case(&output), "{name}");
            assert!(!std::fs::exists(&target).unwrap());
            drop(draft);
            // The second time there's an earlier picture.
            for _ in 0..2 {
                folder.run(&output, &[], &Stop::default()).unwrap();
                let bytes = std::fs::read(&target).unwrap();
                assert!(image::load_from_memory(&bytes).is_ok());
            }
            std::fs::remove_file(&target).unwrap();
        }
        assert_eq!(folder.names(), ["bayer.sg", "half.sg", "in.png"]);
    }

    #[test]
    #[cfg(unix)]
    fn a_link_and_the_permissions_of_an_earlier_picture_stay() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let folder = Folder::new("photo-links");
        let (real, link) = (folder.path("real.png"), folder.path("link.png"));
        std::fs::write(&real, "earlier").unwrap();
        let mode = |mode| std::fs::set_permissions(&real, PermissionsExt::from_mode(mode));
        mode(0o640).unwrap();
        symlink("real.png", &link).unwrap();
        folder.run("link.png", &[], &Stop::default()).unwrap();
        assert!(std::fs::symlink_metadata(&link).unwrap().is_symlink());
        assert!(image::open(&real).is_ok());
        let permissions = std::fs::metadata(&real).unwrap().permissions();
        assert_eq!(permissions.mode() & 0o777, 0o640);

        // A private picture has a private draft, before anything is in it.
        for wanted in [0o600, 0o666] {
            let target = folder.path("private.png");
            let permissions = Some(PermissionsExt::from_mode(wanted));
            let (draft, file) = picture::Draft::beside(target.as_ref(), permissions).unwrap();
            let got = std::fs::metadata(&draft.0).unwrap();
            assert_eq!((got.permissions().mode() & 0o777, got.len()), (wanted, 0));
            drop(file);
        }

        // A link to nothing stays one.
        let lost = folder.path("lost.png");
        symlink("absent.png", &lost).unwrap();
        let names = folder.names();
        assert!(folder.run("lost.png", &[], &Stop::default()).is_err());
        assert!(std::fs::symlink_metadata(&lost).unwrap().is_symlink());
        assert_eq!(folder.names(), names);

        // Somebody protected it, which holds for everyone but root.
        mode(0o440).unwrap();
        if std::fs::File::options().write(true).open(&real).is_err() {
            let before = std::fs::read(&real).unwrap();
            assert!(folder.run("link.png", &[], &Stop::default()).is_err());
            assert!(std::fs::read(&real).unwrap() == before);
        }
    }
}
