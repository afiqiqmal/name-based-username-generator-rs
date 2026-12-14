//! cargo run --release --example bench
use std::time::Instant;

use name_based_username_generator::{Separator, UsernameGenerator};

fn main() {
    let names = [
        "John Smith",
        "Ahmad Hakim bin Ismail",
        "Tan Wei Ming",
        "김민준",
        "राहुल शर्मा",
        "Дмитрий Иванов",
        "José María García",
        "محمد علي",
        "さとう しょうへい",
    ];
    let generator = UsernameGenerator::new().separator(Separator::Dot);

    let start = Instant::now();
    generator.generate("John Smith").unwrap();
    println!("first call: {:?}", start.elapsed());

    let rounds = 20_000;
    let start = Instant::now();
    for i in 0..rounds {
        generator.generate(names[i % names.len()]).unwrap();
    }
    let each = start.elapsed() / rounds as u32;
    println!(
        "generate(): {each:?} each, {:.0} names/sec",
        1.0 / each.as_secs_f64()
    );
}
