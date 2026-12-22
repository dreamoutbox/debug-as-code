fn my_string_fn(name: &str) -> String {
    format!("Hello, {}!", name)
}

fn main() {
    let my_string_out = my_string_fn("abc");
    println!("{}", my_string_out);
}
