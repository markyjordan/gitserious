//! Man pages on disk, wherever a project's roff comes from.

use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};

use super::cmd::Cmd;

/// A man page as roff, ready to write.
pub struct RenderedPage {
    pub name: String,
    pub section: u8,
    pub roff: Vec<u8>,
}

/// Writes each page to `out/man{section}/{name}.{section}`, creating the folders, and returns
/// the paths it wrote. It touches nothing else in `out`.
pub fn write(out: &Path, pages: &[RenderedPage]) -> io::Result<Vec<PathBuf>> {
    pages
        .iter()
        .map(|page| {
            let folder = out.join(format!("man{}", page.section));
            std::fs::create_dir_all(&folder)?;
            let path = folder.join(format!("{}.{}", page.name, page.section));
            std::fs::write(&path, &page.roff)?;
            Ok(path)
        })
        .collect()
}

/// What a linter said about a page.
#[derive(Debug, Eq, PartialEq)]
pub enum Lint {
    Clean,
    /// The linter's messages, each naming the file, line, and column.
    Findings(String),
    /// Why nothing linted the page.
    Skipped(&'static str),
}

/// The linters to try, in order: mandoc, which reports style too, then groff.
const LINTERS: [(&str, &[&str]); 2] = [
    ("mandoc", &["-Tlint", "-Wstyle"]),
    ("groff", &["-man", "-ww", "-z"]),
];

/// Lints the roff in `file` with the first linter installed.
pub fn lint(runner: &dyn Cmd, file: &Path) -> io::Result<Lint> {
    for (program, flags) in LINTERS {
        let args: Vec<&OsStr> = flags
            .iter()
            .map(OsStr::new)
            .chain([file.as_os_str()])
            .collect();
        match runner.run(program, &args) {
            Ok(output) => {
                let findings = format!("{}{}", output.stdout, output.stderr);
                return Ok(match (output.success, findings.trim().is_empty()) {
                    (true, true) => Lint::Clean,
                    (false, true) => {
                        Lint::Findings(format!("{program} failed on {}", file.display()))
                    }
                    (_, false) => Lint::Findings(findings),
                });
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Ok(Lint::Skipped("neither mandoc nor groff is installed"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kit::cmd::{Fake, Output};

    fn output(success: bool, stderr: &str) -> Output {
        Output {
            success,
            stdout: String::new(),
            stderr: stderr.to_owned(),
        }
    }

    #[test]
    fn mandoc_lints_style_too_when_it_is_installed() -> io::Result<()> {
        let runner = Fake::new(vec![
            ("mandoc", output(true, "")),
            ("groff", output(true, "")),
        ]);

        assert_eq!(lint(&runner, Path::new("tool.1"))?, Lint::Clean);
        assert_eq!(runner.calls(), ["mandoc -Tlint -Wstyle tool.1"]);
        Ok(())
    }

    #[test]
    fn what_the_linter_reports_is_a_finding() -> io::Result<()> {
        let message = "mandoc: tool.1:3:1: WARNING: skipping paragraph macro: PP empty\n";
        let runner = Fake::new(vec![("mandoc", output(false, message))]);

        assert_eq!(
            lint(&runner, Path::new("tool.1"))?,
            Lint::Findings(message.to_owned())
        );
        Ok(())
    }

    #[test]
    fn groff_lints_when_mandoc_is_missing() -> io::Result<()> {
        let message = "troff:tool.1:4: warning: macro 'XX' not defined\n";
        let runner = Fake::new(vec![("groff", output(true, message))]);

        assert_eq!(
            lint(&runner, Path::new("tool.1"))?,
            Lint::Findings(message.to_owned())
        );
        assert_eq!(
            runner.calls(),
            ["mandoc -Tlint -Wstyle tool.1", "groff -man -ww -z tool.1"]
        );
        Ok(())
    }

    #[test]
    fn without_a_linter_the_page_is_skipped() -> io::Result<()> {
        let runner = Fake::new(Vec::new());

        assert_eq!(
            lint(&runner, Path::new("tool.1"))?,
            Lint::Skipped("neither mandoc nor groff is installed")
        );
        Ok(())
    }

    fn page(name: &str, section: u8) -> RenderedPage {
        RenderedPage {
            name: name.to_owned(),
            section,
            roff: format!(".TH {name} {section}\n").into_bytes(),
        }
    }

    #[test]
    fn each_page_goes_in_its_sections_folder_named_after_it() -> io::Result<()> {
        let out = tempfile::tempdir()?;
        let kept = out.path().join("man1/kept.1");
        std::fs::create_dir_all(out.path().join("man1"))?;
        std::fs::write(&kept, "kept")?;

        let written = write(out.path(), &[page("tool", 1), page("tool-format", 5)])?;

        assert_eq!(
            written,
            [
                out.path().join("man1/tool.1"),
                out.path().join("man5/tool-format.5")
            ]
        );
        assert_eq!(std::fs::read_to_string(&written[0])?, ".TH tool 1\n");
        assert_eq!(std::fs::read_to_string(&written[1])?, ".TH tool-format 5\n");
        assert_eq!(std::fs::read_to_string(kept)?, "kept");
        Ok(())
    }
}
