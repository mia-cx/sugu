// Throwaway Rust reference. Keep the final owners alive across the RSS sample.
use std::{env, hint::black_box, io, mem, time::Instant};

unsafe extern "C" {
    fn heap_bytes() -> usize;
}

fn report(samples: &mut [u64], hash: u64) {
    // SAFETY: the C helper only reads glibc's process heap statistics.
    let heap = unsafe { heap_bytes() };
    println!("{hash} {heap} 0 0");
    io::stdin().read_line(&mut String::new()).unwrap();
    samples.sort_unstable();
    let n = samples.len();
    let tail = n.div_ceil(100);
    let avg = |s: &[u64]| s.iter().sum::<u64>() as f64 / s.len() as f64;
    println!(
        "{:.2} {} {:.2}",
        avg(samples),
        samples[n - 1 - n / 100],
        avg(&samples[n - tail..])
    );
}

const TILE: usize = 256 * 256 * 4;

fn image(samples: &mut [u64]) {
    let mut doc: [_; 16] = std::array::from_fn(|i| vec![i as u8; TILE]);
    let mut ring: [_; 8] = std::array::from_fn(|_| (0, Vec::new()));
    for (i, t) in samples.iter_mut().enumerate() {
        let start = Instant::now();
        let k = i % doc.len();
        let mut draft = doc[k].clone();
        draft[(i * 17 % (TILE / 4)) * 4] ^= 255;
        let old = mem::replace(&mut doc[k], draft);
        ring[i % ring.len()] = (k, old);
        *t = start.elapsed().as_nanos() as u64;
    }
    let pixels = doc.iter().chain(ring.iter().map(|(_, p)| p));
    let hash = pixels.flatten().map(|&b| b as u64).sum::<u64>()
        + ring.iter().map(|(i, _)| *i as u64).sum::<u64>();
    report(samples, hash);
    black_box((&doc, &ring));
}

fn map(samples: &mut [u64]) {
    let mut map: [_; 1024] = std::array::from_fn(|_| Box::new([0u8; 96]));
    let mut hash = 0;
    for (i, t) in samples.iter_mut().enumerate() {
        let start = Instant::now();
        let k = i * 31 % map.len();
        let old = mem::replace(&mut map[k], Box::new([i as u8; 96]));
        hash += old[i % 96] as u64;
        drop(old);
        *t = start.elapsed().as_nanos() as u64;
    }
    report(samples, hash + map.iter().map(|p| p[0] as u64).sum::<u64>());
    black_box(&map);
}

fn leaf(samples: &mut [u64]) {
    let mut labels = Vec::with_capacity(samples.len());
    let mut doc = Box::new(std::array::from_fn::<_, 64, _>(|i| {
        Box::new([i as u8; 2048])
    }));
    for (i, t) in samples.iter_mut().enumerate() {
        let start = Instant::now();
        let k = i % doc.len();
        let mut next = doc.clone();
        next[k][0] = i as u8;
        labels.push(u64::from_ne_bytes(doc[k][..8].try_into().unwrap()));
        doc = next;
        *t = start.elapsed().as_nanos() as u64;
    }
    let hash = labels.iter().fold(0u64, |acc, &v| acc.wrapping_add(v));
    report(
        samples,
        hash.wrapping_add(doc.iter().flat_map(|p| p.iter()).map(|&b| b as u64).sum()),
    );
    black_box((&labels, &doc));
}

type Symbol = [u64; 3];

fn insert(map: &mut [Symbol], item: Symbol) {
    let mut j = (item[0] as usize * 2654435761) % map.len();
    while map[j][0] != 0 {
        j = (j + 1) % map.len();
    }
    map[j] = item;
}

fn symbols(samples: &mut [u64]) {
    let mut map = vec![[0; 3]; 16];
    for (i, t) in samples.iter_mut().enumerate() {
        let start = Instant::now();
        if i == map.len() / 2 {
            let mut next = vec![[0; 3]; 2 * map.len()];
            for &item in &map {
                if item[0] != 0 {
                    insert(&mut next, item);
                }
            }
            map = next;
        }
        let k = i as u64;
        insert(&mut map, [k + 1, k * 3, k * 3 + 2]);
        *t = start.elapsed().as_nanos() as u64;
    }
    let hash = map
        .iter()
        .enumerate()
        .map(|(i, [key, a, b])| key * i as u64 + a + b)
        .sum();
    report(samples, hash);
    black_box(&map);
}

struct Expr(Option<Box<Expr>>, u64, u64);

fn tree(samples: &mut [u64]) {
    let mut root = None;
    for (i, t) in samples.iter_mut().enumerate() {
        let start = Instant::now();
        root = Some(Box::new(Expr(root, i as u64, i as u64 + 1)));
        *t = start.elapsed().as_nanos() as u64;
    }
    let mut hash = 0;
    let mut cur = root.as_ref();
    while let Some(p) = cur {
        hash += p.1 + p.2;
        cur = p.0.as_ref();
    }
    report(samples, hash);
    while let Some(mut p) = root {
        root = p.0.take();
    }
}

struct Element {
    left: Option<Box<Element>>,
    right: Option<Box<Element>>,
    id: u64,
    style: u64,
}

fn build(i: u64, frame: u64) -> Option<Box<Element>> {
    (i <= 1000).then(|| {
        Box::new(Element {
            id: i,
            style: i ^ frame,
            left: build(i * 2, frame),
            right: build(i * 2 + 1, frame),
        })
    })
}

fn draw(p: &Option<Box<Element>>) -> u64 {
    match p {
        None => 0,
        Some(p) => draw(&p.left) + draw(&p.right) + p.id * p.style,
    }
}

fn ui(samples: &mut [u64]) {
    let mut hash = 0;
    for (i, t) in samples.iter_mut().enumerate() {
        let start = Instant::now();
        let root = build(1, i as u64);
        hash += draw(&root);
        drop(root);
        *t = start.elapsed().as_nanos() as u64;
    }
    report(samples, hash);
}

fn main() {
    let args: Vec<_> = env::args().collect();
    let run = match args[1].as_str() {
        "image" => image,
        "map" => map,
        "leaf" => leaf,
        "tree" => tree,
        "symbols" => symbols,
        "ui" => ui,
        _ => panic!(),
    };
    run(&mut vec![0; args[2].parse().unwrap()]);
}
