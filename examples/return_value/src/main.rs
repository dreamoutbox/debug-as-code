mod summary;

use std::hint;

use crate::summary::Summary;

#[inline(never)]
fn add(a: i32, b: i32) -> i32 {
    let sum = a + b;
    hint::black_box(sum)
}

#[inline(never)]
fn build_summary(name: &str, total: i32) -> Summary {
    let label = format!("{name}:{total}");
    let summary = Summary::new(label, total);
    hint::black_box(summary)
}

fn main() {
    let sum = add(19, 23);
    let summary = build_summary("score", sum);
    println!("{} = {}", summary.label, summary.total);
}
