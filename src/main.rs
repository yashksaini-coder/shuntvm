//! CLI entry point for shuntvm.

use shuntvm::error::ShuntError;

fn main() {
    let err = ShuntError::InvalidToken(String::from("@"));
    println!("Test error: {err}");
}
