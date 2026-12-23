//! Times the parts that decide how fast the program feels:
//! `cargo run --release --example bench -- FOLDER`

use std::path::PathBuf;
use std::time::Instant;

use astrofiles::index::Index;
use astrofiles::model::{Sort, SortBy, read_dir, sort_entries};
use astrofiles::search::search_all;

fn best_of<T>(name: &str, mut work: impl FnMut() -> T) -> T {
    let mut best = f64::MAX;
    let mut result = None;
    for _ in 0..5 {
        let start = Instant::now();
        result = Some(work());
        best = best.min(start.elapsed().as_secs_f64() * 1000.0);
    }
    println!("{name:<28} {best:>9.1} ms");
    result.unwrap()
}

fn main() {
    let folder = PathBuf::from(std::env::args().nth(1).expect("usage: bench FOLDER"));
    let entries = best_of("read the folder", || read_dir(&folder).unwrap());
    println!("  {} items", entries.len());
    for by in [SortBy::Name, SortBy::Modified, SortBy::Size] {
        best_of(&format!("sort by {by:?}"), || sort_entries(&mut entries.clone(), Sort { by, descending: false }));
    }
    let found = best_of("search below it", || search_all(&folder, "99 ext:txt"));
    println!("  {} matches", found.len());

    let start = Instant::now();
    let index = Index::start(vec![folder]);
    while !index.is_done() {
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    println!("{:<28} {:>9.1} ms", "learn the names for go to", start.elapsed().as_secs_f64() * 1000.0);
    println!("  {} names", index.len());
    best_of("go to", || index.find("fi99t", &[], 60));
}
