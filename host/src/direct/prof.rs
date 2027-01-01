//! LOCAL ONLY. Samples the running program with SIGPROF.
use std::sync::Mutex;
pub static NAMES: Mutex<Vec<(usize, String)>> = Mutex::new(Vec::new());
const MAX: usize = 200_000;
static mut SAMPLES: [usize; MAX] = [0; MAX];
static mut CALLERS: [usize; MAX] = [0; MAX];
static mut COUNT: usize = 0;
static mut BASE: usize = 0;
static mut LEN: usize = 0;
unsafe extern "C" {
    fn sigaction(n: i32, new: *const [usize; 19], old: *mut [usize; 19]) -> i32;
    fn setitimer(which: i32, new: *const [i64; 4], old: *mut [i64; 4]) -> i32;
}
extern "C" fn tick(_: i32, _: usize, context: *const u64) {
    unsafe {
        if COUNT < MAX {
            let ip = *context.add(5 + 16) as usize;
            SAMPLES[COUNT] = ip;
            // For a helper, the first return address on the stack that lies in generated code.
            if ip < BASE || ip >= BASE + LEN {
                let sp = *context.add(5 + 15) as *const usize;
                for i in 0..400 {
                    let v = *sp.add(i);
                    if v >= BASE && v < BASE + LEN { CALLERS[COUNT] = v; break; }
                }
            }
            COUNT += 1;
        }
    }
}
pub fn start(base: usize, len: usize) {
    if std::env::var_os("SUGU_PROF").is_none() { return; }
    unsafe {
        BASE = base; LEN = len;
        let mut action = [0usize; 19];
        action[0] = tick as *const () as usize;
        action[17] = 0x10000004; // SA_SIGINFO | SA_RESTART
        assert_eq!(sigaction(27, &action, std::ptr::null_mut()), 0);
        setitimer(2, &[0, 250, 0, 250], std::ptr::null_mut());
    }
}
pub fn stop(bytes: &[u8]) {
    let Some(path) = std::env::var_os("SUGU_PROF") else { return };
    unsafe {
        setitimer(2, &[0; 4], std::ptr::null_mut());
        let mut out = String::new();
        for (at, name) in NAMES.lock().unwrap().iter() { out += &format!("F {at} {name}\n"); }
        for i in 0..COUNT {
            let ip = SAMPLES[i];
            if ip >= BASE && ip < BASE + LEN { out += &format!("G {}\n", ip - BASE); }
            else { out += &format!("H {} {}\n", ip, CALLERS[i].wrapping_sub(BASE)); }
        }
        let path = std::path::PathBuf::from(path);
        std::fs::write(&path, out).unwrap();
        std::fs::write(path.with_extension("bin"), bytes).unwrap();
    }
}
