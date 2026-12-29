//! Compiles a Sugu program's typed IR through several backends and times each.
//!
//! probe FILE.sg direct|clif-none|clif-fast|clif-speed [RUNS]   compile in memory, then run
//! probe FILE.sg object TRIPLE OUTPUT                           write a Cranelift object file
//! probe FILE.sg qbe OUTPUT                                     write QBE source

#[cfg(feature = "clif")]
mod clif;
mod direct;
mod qbe;
mod runtime;

use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let source = std::fs::read_to_string(&args[0]).unwrap();
    let start = Instant::now();
    let program = sugu::compile(&source, &[], true)
        .map_err(|error| error.to_string())
        .unwrap();
    let front = start.elapsed();
    let mode = args[1].as_str();
    match mode {
        #[cfg(feature = "clif")]
        "object" => {
            let start = Instant::now();
            let bytes = clif::object(&program, &args[2]);
            eprintln!(
                "object: {:.2} ms, {} KB",
                start.elapsed().as_secs_f64() * 1e3,
                bytes.len() / 1024
            );
            return std::fs::write(&args[3], bytes).unwrap();
        }
        "qbe" => return std::fs::write(&args[2], qbe::emit(&program)).unwrap(),
        _ => {}
    }
    let runs = args.get(2).map_or(1, |n| n.parse().unwrap());
    let mut times = Vec::new();
    let mut compiled = None;
    for _ in 0..runs {
        let start = Instant::now();
        let result: (Box<dyn Fn()>, usize) = match mode {
            "direct" => {
                let code = direct::compile(&program);
                let size = code.size;
                (Box::new(move || code.run()), size)
            }
            #[cfg(feature = "clif")]
            "clif-none" => clif::jit(&program, &[("opt_level", "none")]),
            #[cfg(feature = "clif")]
            "clif-fast" => clif::jit(
                &program,
                &[("opt_level", "none"), ("regalloc_algorithm", "single_pass")],
            ),
            #[cfg(feature = "clif")]
            "clif-speed" => clif::jit(&program, &[("opt_level", "speed")]),
            _ => panic!("unknown mode {mode}"),
        };
        times.push(start.elapsed().as_secs_f64() * 1e3);
        compiled = Some(result);
    }
    times.sort_by(f64::total_cmp);
    let (entry, size) = compiled.unwrap();
    let start = Instant::now();
    entry();
    let ran = start.elapsed().as_secs_f64() * 1e3;
    let median = times[times.len() / 2];
    eprintln!(
        "{mode}: front end {:.2} ms, codegen {median:.3} ms ({:.2} us per function), {size} bytes of code, ran {ran:.2} ms",
        front.as_secs_f64() * 1e3,
        median * 1e3 / program.functions.len() as f64,
    );
}
