//! Only extract fixed, hash-pinned archives into a new private directory.
//! Never launch the downloaded installers, their scripts or a shell.
use crate::drivers::{Bundle, Family, Source};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{self, Read, Seek, SeekFrom},
    path::Path,
};

pub fn verify(source: &Source, file: &mut File) -> io::Result<()> {
    file.rewind()?;
    let mut hash = Sha256::new();
    if io::copy(file, &mut hash)? != source.bytes
        || format!("{:x}", hash.finalize()) != source.sha256
    {
        return Err(io::Error::other("Taille ou empreinte SHA-256 incorrecte."));
    }
    file.rewind()
}

// The reviewed NVIDIA package has an embedded 7z archive after the PE stub.
// Keep the original file handle open: no repeated network fetch or buffer of
// the whole driver package in RAM.
struct Embedded(File);
const START: u64 = 1_100_324;
impl Read for Embedded {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.0.read(buf)
    }
}
impl Seek for Embedded {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        let target = match pos {
            SeekFrom::Start(n) => {
                SeekFrom::Start(n.checked_add(START).ok_or(io::ErrorKind::InvalidInput)?)
            }
            p => p,
        };
        self.0
            .seek(target)?
            .checked_sub(START)
            .ok_or(io::ErrorKind::InvalidInput.into())
    }
}

fn save(root: &Path, name: &str, data: &mut dyn Read, left: &mut u64) -> io::Result<()> {
    let path = name.replace('\\', "/");
    if path.len() > 220
        || path.split('/').any(|p| {
            p.is_empty()
                || p == "."
                || p == ".."
                || p.ends_with(['.', ' '])
                || p.contains([':', '\0'])
                || p.chars().any(char::is_control)
        })
    {
        return Err(io::Error::other("Chemin d’archive invalide."));
    }
    let file = root.join(&path);
    fs::create_dir_all(file.parent().unwrap())?;
    let mut target = File::create_new(&file)?;
    let count = io::copy(&mut data.take(*left + 1), &mut target)?;
    *left = left
        .checked_sub(count)
        .ok_or_else(|| io::Error::other("Archive trop volumineuse."))?;
    Ok(())
}

pub fn unpack(bundle: Bundle, mut file: File, root: &Path) -> io::Result<()> {
    verify(&bundle.source(), &mut file)?;
    fs::create_dir(root)?;
    let mut left = if bundle == Bundle::Nvidia {
        4_500_000_000
    } else {
        500_000_000
    };
    match bundle {
        Bundle::Nvidia => {
            let mut reader = sevenz_rust2::ArchiveReader::new_with_memory_limit(
                Embedded(file),
                sevenz_rust2::Password::empty(),
                384 * 1024,
            )
            .map_err(io::Error::other)?;
            reader
                .for_each_entries(|entry, data| {
                    let name = entry.name().replace('\\', "/");
                    if !entry.is_directory()
                        && ["Display.Driver/", "HDAudio/", "NvVAD/"]
                            .iter()
                            .any(|d| name.starts_with(d))
                    {
                        save(root, &name, data, &mut left)?;
                    }
                    Ok(true)
                })
                .map_err(io::Error::other)?;
        }
        Bundle::IntelWifi => {
            let mut archive = zip::ZipArchive::new(file)?;
            for i in 0..archive.len() {
                let mut entry = archive.by_index(i)?;
                let name = entry.name()?.into_owned();
                if !name.contains(['\\', '/']) && entry.is_file() {
                    save(root, &name, &mut entry, &mut left)?;
                }
            }
        }
        _ => {
            let mut cab = cab::Cabinet::new(file)?;
            let names: Vec<_> = cab
                .folder_entries()
                .flat_map(|f| f.file_entries())
                .map(|e| e.name().to_owned())
                .collect();
            for name in names {
                save(root, &name, &mut cab.read_file(&name)?, &mut left)?;
            }
        }
    }
    for family in Family::ALL {
        let c = family.component();
        if c.bundle == bundle && !root.join(c.inf).is_file() {
            return Err(io::Error::other(format!(
                "Fichier attendu absent : {}",
                c.inf
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_changed_archives_and_unsafe_names() {
        let dir = tempfile::tempdir().unwrap();
        let mut file = tempfile::tempfile().unwrap();
        assert!(verify(&Bundle::Nvidia.source(), &mut file).is_err());
        for name in [
            "/test",
            "../file",
            "dir/../file",
            r"..\file",
            "C:/dir/file",
            "data:payload",
            "x./file",
        ] {
            assert!(save(dir.path(), name, &mut io::empty(), &mut 100).is_err());
        }
        let mut left = 10;
        save(dir.path(), "x.inf", &mut &b"ok"[..], &mut left).unwrap();
        assert_eq!(left, 8);
        assert!(save(dir.path(), "x.inf", &mut io::empty(), &mut left).is_err());
    }

    #[test]
    #[ignore = "Offline inspection only. Supply original approved packages in SENTINEL_FIXTURES."]
    fn inspect_official_archives() {
        let base = std::env::var_os("SENTINEL_FIXTURES").unwrap();
        for (bundle, name) in [
            (Bundle::Ethernet, "ethernet.cab"),
            (Bundle::Mei, "mei.cab"),
            (Bundle::Bluetooth, "bluetooth.cab"),
            (Bundle::IntelWifi, "wifi.zip"),
            (Bundle::Nvidia, "nvidia.exe"),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path().join("drivers");
            let file = File::open(Path::new(&base).join(name)).unwrap();
            println!("Checking {name}");
            unpack(bundle, file, &root).unwrap();
            for family in Family::ALL {
                let c = family.component();
                if c.bundle != bundle {
                    continue;
                }
                let raw = fs::read(root.join(c.inf)).unwrap();
                let inf = if raw.starts_with(&[255, 254]) {
                    String::from_utf16(
                        &raw[2..]
                            .as_chunks::<2>()
                            .0
                            .iter()
                            .map(|p| u16::from_le_bytes(*p))
                            .collect::<Vec<_>>(),
                    )
                    .unwrap()
                } else {
                    String::from_utf8_lossy(&raw).into_owned()
                }
                .to_ascii_uppercase();
                assert!(
                    inf.lines()
                        .any(|line| line.starts_with("DRIVERVER") && line.contains(c.version)),
                    "{} {}",
                    c.inf,
                    c.version
                );
                assert!(inf.contains("CATALOGFILE"));
                for line in include_str!("../assets/driver-models.txt")
                    .lines()
                    .filter(|l| l.starts_with(c.key))
                {
                    let mut fields = line.split_whitespace().skip(1);
                    let prefix = fields.next().unwrap();
                    for suffix in fields {
                        let id = format!("{prefix}{suffix}");
                        assert!(inf.contains(&id), "{} {id}", c.inf);
                    }
                }
            }
        }
    }
}
