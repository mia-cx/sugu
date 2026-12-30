use crate::durations::summary;

pub fn run() {
    for times in [&[][..], &[17], &[12, 3, 21, 6], &[4, 6, 0], &[1000000000, 1000000000]] {
        println!("{}", summary(times));
    }
}
