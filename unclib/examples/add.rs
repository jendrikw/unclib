use std::error::Error;
use unclib::UncNumber;

fn main() -> Result<(), Box<dyn Error>> {
    unclib::init()?;
    let a = UncNumber::new(42.0);
    let b = UncNumber::new(43.0);

    Ok(())
}
