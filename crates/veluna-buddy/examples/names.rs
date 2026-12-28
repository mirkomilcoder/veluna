//! Names every animation: `cargo run -p veluna-buddy --example names`.

fn main() {
    for clip in veluna_buddy::clips::library() {
        println!("{}", clip.name);
    }
}
