//! What a GitHub Actions step hands to the steps after it.

use std::io::{self, Write};
use std::path::Path;

/// Appends each `name=value` pair to the step's outputs file, when the step has one.
pub fn write_outputs(file: Option<&Path>, pairs: &[(&str, String)]) -> io::Result<()> {
    let Some(file) = file else {
        return Ok(());
    };
    let mut outputs = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(file)?;
    for (name, value) in pairs {
        writeln!(outputs, "{name}={value}")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outputs_append_one_line_per_pair() -> io::Result<()> {
        let folder = tempfile::tempdir()?;
        let file = folder.path().join("output");
        std::fs::write(&file, "earlier=1\n")?;

        write_outputs(Some(&file), &[("a", "x".to_owned()), ("b", String::new())])?;
        write_outputs(None, &[("ignored", "y".to_owned())])?;
        assert_eq!(std::fs::read_to_string(&file)?, "earlier=1\na=x\nb=\n");
        Ok(())
    }
}
