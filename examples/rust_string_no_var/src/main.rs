fn my_string_fn(name: &str) -> String {
    format!("Hello, {}!", name)
}

fn main() {
    my_string_fn("abc");
}
