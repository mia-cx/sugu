//! Random functions run as machine code and in the interpreter, with every budget.
//!
//! `ENTRY_SEEDS=5000 cargo test --release --test entry_random` tries more of them, and
//! `ENTRY_FIRST=1234 ENTRY_SEEDS=1` repeats one.
use std::fmt::Write;
use sugu::{Runtime, Script};

/// Small numbers mostly, and large ones that make an overflow likely.
const NUMBERS: [&str; 9] = [
    "0",
    "1",
    "2",
    "3",
    "7",
    "-1",
    "2147483647",
    "-2147483647",
    "65536",
];

#[derive(Clone, Copy, PartialEq)]
enum Ty {
    Int,
    Bool,
    List,
}

impl Ty {
    fn name(self) -> &'static str {
        match self {
            Ty::Int => "Int",
            Ty::Bool => "Bool",
            Ty::List => "Array<Int>",
        }
    }
}

struct Writer {
    state: u64,
    out: String,
    /// Each function may call the ones before it.
    functions: Vec<(Vec<Ty>, Ty)>,
    scope: Vec<(String, Ty)>,
    returns: Ty,
    names: usize,
    loops: usize,
}

impl Writer {
    /// A number below `n` (splitmix64).
    fn below(&mut self, n: usize) -> usize {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) % n as u64) as usize
    }

    fn pick<'a>(&mut self, of: &[&'a str]) -> &'a str {
        of[self.below(of.len())]
    }

    fn name(&mut self, prefix: &str) -> String {
        self.names += 1;
        format!("{prefix}{}", self.names)
    }

    fn variable(&mut self, ty: Ty) -> Option<String> {
        let known: Vec<_> = self.scope.iter().filter(|(_, t)| *t == ty).collect();
        if known.is_empty() {
            return None;
        }
        let known: Vec<String> = known.into_iter().map(|(name, _)| name.clone()).collect();
        Some(known[self.below(known.len())].clone())
    }

    /// Writes something that can't use this list, because it is moved or borrowed there.
    fn without<T>(&mut self, list: &str, write: impl FnOnce(&mut Self) -> T) -> T {
        let at = self
            .scope
            .iter()
            .position(|(name, _)| name == list)
            .unwrap();
        let entry = self.scope.remove(at);
        let written = write(self);
        self.scope.insert(at, entry);
        written
    }

    /// A call of an earlier function with this result. `given` takes the place of one list.
    fn call(&mut self, ty: Ty, depth: usize, mut given: Option<&str>) -> Option<String> {
        let fits: Vec<usize> = (0..self.functions.len())
            .filter(|&i| self.functions[i].1 == ty)
            .collect();
        if fits.is_empty() || depth == 0 {
            return None;
        }
        let at = fits[self.below(fits.len())];
        let types = self.functions[at].0.clone();
        let mut args = Vec::new();
        for ty in types {
            args.push(match given {
                Some(list) if ty == Ty::List => {
                    given = None;
                    format!("move {list}")
                }
                _ => self.value(ty, depth - 1),
            });
        }
        given
            .is_none()
            .then(|| format!("f{at}({})", args.join(", ")))
    }

    /// A list is always a new one, because a variable would have to move.
    fn value(&mut self, ty: Ty, depth: usize) -> String {
        if self.below(5) == 0
            && let Some(call) = self.call(ty, depth, None)
        {
            return call;
        }
        match ty {
            Ty::Int => self.int(depth),
            Ty::Bool => self.bool(depth),
            Ty::List => {
                let items: Vec<_> = (0..self.below(4)).map(|_| self.int(0)).collect();
                format!("[{}]", items.join(", "))
            }
        }
    }

    fn int(&mut self, depth: usize) -> String {
        if depth == 0 || self.below(4) == 0 {
            return match self.variable(Ty::Int) {
                Some(name) if self.below(3) > 0 => name,
                _ => self.pick(&NUMBERS).into(),
            };
        }
        if self.below(3) == 0
            && let Some(list) = self.variable(Ty::List)
        {
            return match self.below(3) {
                0 => format!("Array#len(&{list})"),
                _ => format!("{list}[{}]", self.index(&list, depth - 1)),
            };
        }
        if self.below(8) == 0 {
            return format!("(-{})", self.int(0).replace('-', ""));
        }
        let op = self.pick(&["+", "+", "-", "*", "/", "%"]);
        format!("({} {op} {})", self.int(depth - 1), self.int(depth - 1))
    }

    /// Mostly inside the list, unless it is empty.
    fn index(&mut self, list: &str, depth: usize) -> String {
        match self.below(4) {
            0 => self.int(depth),
            1 => "0".into(),
            _ => format!("Array#len(&{list}) - 1"),
        }
    }

    fn bool(&mut self, depth: usize) -> String {
        if depth == 0 || self.below(5) == 0 {
            return match self.variable(Ty::Bool) {
                Some(name) if self.below(3) > 0 => name,
                _ => self.pick(&["true", "false"]).into(),
            };
        }
        let depth = depth - 1;
        match self.below(4) {
            0 => format!("(not {})", self.bool(depth)),
            1 => {
                let op = self.pick(&["and", "or"]);
                format!("({} {op} {})", self.bool(depth), self.bool(depth))
            }
            _ => {
                let op = self.pick(&["<", ">", "<=", ">=", "==", "!="]);
                format!("({} {op} {})", self.int(depth), self.int(depth))
            }
        }
    }

    fn block(&mut self, depth: usize) {
        let outer = self.scope.len();
        self.out.push_str("{\n");
        for _ in 0..1 + self.below(4) {
            self.statement(depth);
        }
        self.scope.truncate(outer);
        self.out.push('}');
    }

    /// Ends the block that it is in, so it always stands behind an `if`.
    fn leave(&mut self) {
        let condition = self.bool(1);
        let what = match self.below(3) {
            0 if self.loops > 0 => "break".into(),
            1 if self.loops > 0 => "continue".into(),
            _ => format!("return {}", self.value(self.returns, 1)),
        };
        write!(self.out, "if {condition} {{ {what} }}").unwrap();
    }

    fn statement(&mut self, depth: usize) {
        let list = self.variable(Ty::List);
        match (self.below(16), list) {
            (0..=2, _) => {
                let ty = [Ty::Int, Ty::Int, Ty::Bool, Ty::List][self.below(4)];
                let (value, name) = (self.value(ty, 2), self.name("v"));
                writeln!(self.out, "let {name}: {} = {value}", ty.name()).unwrap();
                self.scope.push((name, ty));
            }
            (3..=4, _) => {
                let ty = [Ty::Int, Ty::Bool, Ty::List][self.below(3)];
                // A loop's own variable can't change, and its name says so.
                if let Some(name) = self.variable(ty)
                    && !name.starts_with('i')
                {
                    let value = self.value(ty, 2);
                    let op = match ty {
                        Ty::Int => self.pick(&["=", "+=", "-=", "*=", "/="]),
                        _ => "=",
                    };
                    writeln!(self.out, "{name} {op} {value}").unwrap();
                }
            }
            (5..=6, Some(list)) => {
                let value = self.int(2);
                writeln!(self.out, "Array#push(&mut {list}, {value})").unwrap();
            }
            (7..=8, Some(list)) => {
                let (at, value) = (self.index(&list, 1), self.int(2));
                let op = self.pick(&["=", "+=", "*="]);
                writeln!(self.out, "{list}[{at}] {op} {value}").unwrap();
            }
            (9, Some(list)) => {
                if let Some(call) = self.without(&list, |w| w.call(Ty::List, 2, Some(&list))) {
                    writeln!(self.out, "{list} = {call}").unwrap();
                }
            }
            (10, Some(list)) => {
                let (new, name) = (
                    self.without(&list, |w| w.value(Ty::List, 1)),
                    self.name("v"),
                );
                writeln!(self.out, "let {name} = replace(&mut {list}, {new})").unwrap();
                self.scope.push((name, Ty::List));
            }
            (11, Some(list)) if depth > 0 => {
                let (name, value) = (self.name("i"), self.without(&list, |w| w.int(1)));
                writeln!(
                    self.out,
                    "for {name} in &mut {list} {{ {name} += {value} }}"
                )
                .unwrap();
            }
            (12..=13, _) if depth > 0 => {
                let condition = self.bool(2);
                write!(self.out, "if {condition} ").unwrap();
                self.block(depth - 1);
                if self.below(2) == 0 {
                    self.out.push_str(" else ");
                    self.block(depth - 1);
                }
            }
            (14, _) if depth > 0 => {
                self.loops += 1;
                // Fuel ends the ones that nothing else does.
                if self.below(3) == 0 {
                    let condition = self.bool(2);
                    write!(self.out, "while {condition} ").unwrap();
                    self.block(depth - 1);
                } else {
                    let (name, rounds) = (self.name("i"), self.below(5));
                    write!(self.out, "for {name} in 0..{rounds} ").unwrap();
                    self.scope.push((name, Ty::Int));
                    self.block(depth - 1);
                    self.scope.pop();
                }
                self.loops -= 1;
            }
            _ => self.leave(),
        }
        self.out.push('\n');
    }

    fn function(&mut self, name: &str, params: &[Ty], returns: Ty) {
        self.scope = params
            .iter()
            .enumerate()
            .map(|(i, &ty)| (format!("p{i}"), ty))
            .collect();
        self.returns = returns;
        let list: Vec<_> = self
            .scope
            .iter()
            .map(|(name, ty)| format!("{name}: {}", ty.name()))
            .collect();
        writeln!(
            self.out,
            "fn {name}({}) -> {} {{",
            list.join(", "),
            returns.name()
        )
        .unwrap();
        for _ in 0..2 + self.below(6) {
            self.statement(2);
        }
        let result = match (returns, self.variable(Ty::List)) {
            (Ty::List, Some(list)) => format!("move {list}"),
            _ => self.value(returns, 2),
        };
        writeln!(self.out, "return {result}\n}}").unwrap();
    }
}

/// The source of a script with an entry `run`.
fn script(seed: u64) -> String {
    let mut w = Writer {
        state: seed,
        out: String::new(),
        functions: Vec::new(),
        scope: Vec::new(),
        returns: Ty::Int,
        names: 0,
        loops: 0,
    };
    for i in 0..w.below(4) {
        let params: Vec<Ty> = (0..w.below(9))
            .map(|_| [Ty::Int, Ty::Int, Ty::Bool, Ty::List][w.below(4)])
            .collect();
        let returns = [Ty::Int, Ty::Bool, Ty::List][w.below(3)];
        w.function(&format!("f{i}"), &params, returns);
        w.functions.push((params, returns));
    }
    w.function("run", &[Ty::List, Ty::Int, Ty::List, Ty::Int], Ty::List);
    w.out
}

/// An error with everything in it, such as the place of a panic.
type Outcome = Result<Vec<i32>, String>;

const NO_FUEL: &str = "OutOfFuel";

fn call(rt: &mut Runtime, script: &Script, n: i32, fuel: u64, heap: usize) -> Outcome {
    rt.set_fuel(fuel);
    rt.set_heap_limit(heap);
    let lists = (
        vec![3, -1, i32::MAX, 0, 12],
        vec![i32::MIN; (n & 1) as usize],
    );
    rt.call_as(script, "run", (lists.0, n, lists.1, 2 - n))
        .map_err(|e| format!("{e:?}"))
}

#[test]
fn both_ways_agree_for_every_budget() {
    let number = |name: &str, or| {
        std::env::var(name).map_or(or, |text| text.parse::<u64>().expect("a number"))
    };
    let (first, seeds) = (number("ENTRY_FIRST", 0), number("ENTRY_SEEDS", 300));
    // More than any of these scripts needs, unless it never ends.
    const FUEL: u64 = 3000;
    const HEAP: usize = 1 << 20;
    let [mut generated, mut finished, mut panicked, mut endless] = [0; 4];
    for seed in first..first + seeds {
        let source = script(seed);
        let mut rt = Runtime::new();
        // Adding stop checks must preserve the exact fuel and heap limits.
        if seed.is_multiple_of(2) {
            rt.set_stop(Some(Default::default()));
        }
        let slow = rt
            .compile(&source)
            .unwrap_or_else(|e| panic!("seed {seed}: {e}\n{source}"));
        let fast = rt.compile_entry(&source, "run").unwrap();
        generated += u64::from(fast.generated());
        for n in [0, 1, -7] {
            let whole = call(&mut rt, &slow, n, FUEL, HEAP);
            *match &whole {
                Ok(_) => &mut finished,
                Err(e) if e == NO_FUEL => &mut endless,
                Err(_) => &mut panicked,
            } += 1;
            let check = |rt: &mut Runtime, fuel, heap| {
                let (want, got) = (
                    call(rt, &slow, n, fuel, heap),
                    call(rt, &fast, n, fuel, heap),
                );
                assert!(
                    got == want,
                    "seed {seed}, n {n}, fuel {fuel}, heap {heap}:\n{got:?} as machine code\n{want:?} interpreted\n{source}"
                );
                want
            };
            check(&mut rt, FUEL, HEAP).ok();
            // Every budget up to the end of the script, or enough rounds of an endless loop.
            for fuel in 0..200 {
                let small = check(&mut rt, fuel, HEAP);
                if small.is_err() {
                    // What stopped halfway must leave nothing behind for the next call.
                    assert!(
                        call(&mut rt, &fast, n, FUEL, HEAP) == whole,
                        "seed {seed}, after fuel {fuel}"
                    );
                }
                if small == whole && small != Err(NO_FUEL.into()) {
                    break;
                }
            }
            for heap in (0..400).step_by(4) {
                check(&mut rt, FUEL, heap).ok();
            }
        }
    }
    println!(
        "{generated} of {seeds} as machine code; {finished} calls finished, {panicked} panicked, {endless} never end"
    );
    if cfg!(generator) && seeds > 20 {
        assert!(
            generated * 10 > seeds * 9,
            "too few get machine code to compare"
        );
        assert!(
            finished.min(panicked).min(endless) > 0,
            "the scripts became too much alike"
        );
    }
}
