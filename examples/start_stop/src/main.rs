use std::hint;
use std::thread;
use std::time::Duration;

#[inline(never)]
fn tick(step: u32) -> u32 {
    hint::black_box(step + 1)
}

fn main() {
    let mut step = 0;
    loop {
        step = tick(step);
        thread::sleep(Duration::from_millis(100));
    }
}
