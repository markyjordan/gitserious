//! Release archives: writing a staged folder as `.tar.gz` or `.zip`, reading one back, and
//! the SHA-256 digests that name them.

use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

/// `bytes` as lowercase hexadecimal.
fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut text, byte| {
            let _ = write!(text, "{byte:02x}");
            text
        })
}

/// The SHA-256 of the file at `path`.
pub fn sha256_file(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 1 << 20];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hex(&hasher.finalize()))
}

/// `<digest>  <name>` lines for every file in `folder` but SHA256SUMS, in byte order of
/// name, as `shasum -a 256` lists them: the folder's SHA256SUMS.
pub fn checksum_index(folder: &Path) -> io::Result<String> {
    let mut names = Vec::new();
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if entry.path().is_file() && name != "SHA256SUMS" {
            names.push(name);
        }
    }
    names.sort();
    names
        .iter()
        .map(|name| Ok(format!("{}  {name}\n", sha256_file(&folder.join(name))?)))
        .collect()
}

/// Every file below `stage`, as its `/`-separated path below `stage` and its path, sorted.
fn staged_files(stage: &Path) -> io::Result<Vec<(String, PathBuf)>> {
    let mut found = Vec::new();
    let mut folders = vec![stage.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder)? {
            let path = entry?.path();
            if path.is_dir() {
                folders.push(path);
            } else if path.is_file() {
                let name = path
                    .strip_prefix(stage)
                    .map_err(io::Error::other)?
                    .components()
                    .map(|part| part.as_os_str().to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("/");
                found.push((name, path));
            }
        }
    }
    found.sort();
    Ok(found)
}

/// The Unix permission bits of `path`, or 0o644 where there are none.
fn mode(path: &Path) -> io::Result<u32> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        Ok(std::fs::metadata(path)?.permissions().mode() & 0o7777)
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        Ok(0o644)
    }
}

/// Writes every file below `stage`, and no folder, to a gzip-compressed PAX tar at `out`.
/// The files named in `executables` are marked 0o755, the rest keep their own permission
/// bits, so an archive built where files have none still holds a runnable binary.
pub fn write_tar_gz(stage: &Path, out: &Path, executables: &[&str]) -> io::Result<()> {
    let encoder = flate2::write::GzEncoder::new(File::create(out)?, flate2::Compression::default());
    let mut archive = tar::Builder::new(encoder);
    for (name, path) in staged_files(stage)? {
        let bytes = std::fs::read(&path)?;
        let mut header = tar::Header::new_ustar();
        header.set_size(bytes.len() as u64);
        let permissions = if executables.contains(&name.as_str()) {
            0o755
        } else {
            mode(&path)?
        };
        header.set_mode(permissions);
        header.set_entry_type(tar::EntryType::Regular);
        archive.append_data(&mut header, &name, bytes.as_slice())?;
    }
    archive.into_inner()?.finish()?.flush()
}

/// Writes every file below `stage`, and no folder, to a deflated zip at `out`. The files
/// named in `executables` are marked 0o755, the rest keep their own permission bits. Every
/// entry is recorded as made on Unix, so its mode is kept wherever the zip is written.
pub fn write_zip(stage: &Path, out: &Path, executables: &[&str]) -> io::Result<()> {
    let mut archive = zip::ZipWriter::new(File::create(out)?);
    for (name, path) in staged_files(stage)? {
        let permissions = if executables.contains(&name.as_str()) {
            0o755
        } else {
            mode(&path)?
        };
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .system(zip::System::Unix)
            .unix_permissions(permissions);
        archive
            .start_file(name.as_str(), options)
            .map_err(io::Error::other)?;
        archive.write_all(&std::fs::read(&path)?)?;
    }
    archive.finish().map_err(io::Error::other)?;
    Ok(())
}

/// What an archive member is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    File,
    Folder,
    /// A link, device, or anything else that is not a regular file or folder.
    Other,
}

/// One member of an archive.
#[derive(Debug)]
pub struct Member {
    pub name: String,
    pub kind: Kind,
    pub mode: u32,
}

/// Every member of the gzip-compressed tar at `path`, in archive order, without its PAX
/// headers.
pub fn read_tar_gz(path: &Path) -> io::Result<Vec<Member>> {
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(File::open(path)?));
    let mut members = Vec::new();
    for entry in archive.entries()? {
        let entry = entry?;
        let header = entry.header();
        // PAX headers describe other members, as git archive's commit id does; tar readers
        // apply them rather than list them.
        if matches!(
            header.entry_type(),
            tar::EntryType::XGlobalHeader | tar::EntryType::XHeader
        ) {
            continue;
        }
        let kind = match header.entry_type() {
            tar::EntryType::Regular | tar::EntryType::Continuous => Kind::File,
            tar::EntryType::Directory => Kind::Folder,
            _ => Kind::Other,
        };
        let mode = header.mode()?;
        let name = entry.path()?.to_string_lossy().replace('\\', "/");
        members.push(Member { name, kind, mode });
    }
    Ok(members)
}

/// Every member of the zip at `path`, in archive order.
pub fn read_zip(path: &Path) -> io::Result<Vec<Member>> {
    let mut archive = zip::ZipArchive::new(File::open(path)?).map_err(io::Error::other)?;
    let mut members = Vec::new();
    for index in 0..archive.len() {
        let file = archive.by_index(index).map_err(io::Error::other)?;
        let kind = if file.is_dir() {
            Kind::Folder
        } else {
            Kind::File
        };
        let name = file.name().map_err(io::Error::other)?.into_owned();
        let mode = file.unix_mode().unwrap_or(0o644);
        members.push(Member { name, kind, mode });
    }
    Ok(members)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stage() -> io::Result<tempfile::TempDir> {
        let stage = tempfile::tempdir()?;
        std::fs::create_dir_all(stage.path().join("man/man1"))?;
        std::fs::write(stage.path().join("README.md"), "readme")?;
        std::fs::write(stage.path().join("man/man1/tool.1"), ".TH TOOL 1")?;
        std::fs::write(stage.path().join("tool"), "binary")?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(
                stage.path().join("tool"),
                std::fs::Permissions::from_mode(0o755),
            )?;
            std::fs::set_permissions(
                stage.path().join("README.md"),
                std::fs::Permissions::from_mode(0o644),
            )?;
        }
        Ok(stage)
    }

    #[test]
    fn a_file_digest_is_its_lowercase_hex_sha256() -> io::Result<()> {
        let folder = tempfile::tempdir()?;
        let path = folder.path().join("abc");
        std::fs::write(&path, "abc")?;
        assert_eq!(
            sha256_file(&path)?,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        Ok(())
    }

    #[test]
    fn a_tarball_holds_the_staged_files_sorted_with_their_modes() -> io::Result<()> {
        let stage = stage()?;
        let out = tempfile::tempdir()?;
        let archive = out.path().join("tool.tar.gz");
        write_tar_gz(stage.path(), &archive, &["tool"])?;

        let members = read_tar_gz(&archive)?;
        let names: Vec<_> = members.iter().map(|member| member.name.as_str()).collect();
        assert_eq!(names, ["README.md", "man/man1/tool.1", "tool"]);
        assert!(members.iter().all(|member| member.kind == Kind::File));
        assert_eq!(members[2].mode, 0o755);
        #[cfg(unix)]
        assert_eq!(members[0].mode, 0o644);
        Ok(())
    }

    #[test]
    fn pax_headers_are_not_members() -> io::Result<()> {
        let out = tempfile::tempdir()?;
        let archive_path = out.path().join("source.tar.gz");
        let encoder = flate2::write::GzEncoder::new(
            File::create(&archive_path)?,
            flate2::Compression::default(),
        );
        let mut builder = tar::Builder::new(encoder);
        let comment = b"52 comment=0123456789abcdef0123456789abcdef01234567\n";
        let mut global = tar::Header::new_ustar();
        global.set_entry_type(tar::EntryType::XGlobalHeader);
        global.set_size(comment.len() as u64);
        builder.append_data(&mut global, "pax_global_header", comment.as_slice())?;
        let mut file = tar::Header::new_ustar();
        file.set_size(2);
        file.set_mode(0o644);
        builder.append_data(&mut file, "source-1.0.0/Cargo.toml", b"[]".as_slice())?;
        builder.into_inner()?.finish()?;

        let names: Vec<_> = read_tar_gz(&archive_path)?
            .into_iter()
            .map(|member| member.name)
            .collect();
        assert_eq!(names, ["source-1.0.0/Cargo.toml"]);
        Ok(())
    }

    #[test]
    fn a_zip_holds_the_staged_files_and_marks_the_executable() -> io::Result<()> {
        let stage = stage()?;
        let out = tempfile::tempdir()?;
        let archive = out.path().join("tool.zip");
        write_zip(stage.path(), &archive, &["tool"])?;

        let members = read_zip(&archive)?;
        let names: Vec<_> = members.iter().map(|member| member.name.as_str()).collect();
        assert_eq!(names, ["README.md", "man/man1/tool.1", "tool"]);
        assert_eq!(members[2].mode & 0o777, 0o755);
        Ok(())
    }
}
