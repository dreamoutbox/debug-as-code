use std::hint;

#[inline(never)]
fn inner(x: i32, y: i32) -> i32 {
    let sum = x + y;
    hint::black_box(sum)
}

#[inline(never)]
fn outer(count: i32) -> i32 {
    let base = count * 10;
    hint::black_box(inner(base, 5))
}

fn main() {
    let result = outer(3);
    println!("result = {result}");
}
