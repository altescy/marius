//! Detect external edits without retaining the original file in memory.
use super::Document;
use anyhow::{Result, ensure};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, BufWriter, Read, Write},
    path::{Path, PathBuf},
};

#[derive(Clone)]
pub struct Origin {
    pub path: PathBuf,
    length: u64,
    digest: [u8; 32],
}

// Hash the exact file bytes as they pass between the file and the JSON
// buffer. The baseline must include whitespace and unknown fields, but
// retaining a second copy of every attachment and output is unnecessary.
struct TrackedFile<'a> {
    file: &'a mut fs::File,
    hash: Sha256,
}

impl<'a> TrackedFile<'a> {
    fn new(file: &'a mut fs::File) -> Self {
        Self {
            file,
            hash: Sha256::new(),
        }
    }

    fn digest(self) -> [u8; 32] {
        self.hash.finalize().into()
    }
}

impl Read for TrackedFile<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.file.read(buf)?;
        self.hash.update(&buf[..n]);
        Ok(n)
    }
}

impl Write for TrackedFile<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.file.write(buf)?;
        self.hash.update(&buf[..n]);
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

impl Origin {
    pub(super) fn open(path: &Path) -> Result<(Self, Map<String, Value>)> {
        let path = path.canonicalize()?;
        let mut file = fs::File::open(&path)?;
        let size = usize::try_from(file.metadata()?.len())?;
        // Temporary anonymous pages return to the OS as soon as parsing ends.
        // A mapping of the file itself would be unsafe if another editor truncated it.
        let mut bytes = memmap2::MmapMut::map_anon(size)?;
        file.read_exact(&mut bytes)?;
        ensure!(file.read(&mut [0])? == 0, "Notebook changed while opening");
        let (fields, digest) = decode(&bytes)?;
        Ok((
            Self {
                path,
                length: size as u64,
                digest,
            },
            fields,
        ))
    }

    pub(super) fn encode(path: &Path, file: &mut fs::File, document: &Document) -> Result<Self> {
        let mut output = TrackedFile::new(file);
        {
            let mut buffer = BufWriter::with_capacity(64 * 1024, &mut output);
            document.encode_to(&mut buffer)?;
            buffer.flush()?;
        }
        let digest = output.digest();
        Ok(Self {
            path: path.to_owned(),
            length: file.metadata()?.len(),
            digest,
        })
    }

    pub(super) fn on_disk(path: &Path) -> Result<Self> {
        let mut file = fs::File::open(path)?;
        let mut source = TrackedFile::new(&mut file);
        let length = io::copy(&mut source, &mut io::sink())?;
        Ok(Self {
            path: path.to_owned(),
            length,
            digest: source.digest(),
        })
    }

    pub(super) fn matches_disk(&self) -> Result<bool> {
        if self.path.metadata()?.len() != self.length {
            return Ok(false);
        }
        Ok(Self::on_disk(&self.path)?.digest == self.digest)
    }
}

// Overlap hashing with parsing for large outputs. Avoid a thread for small files.
fn decode(bytes: &[u8]) -> Result<(Map<String, Value>, [u8; 32])> {
    let digest = || Sha256::digest(bytes).into();
    if bytes.len() < 1024 * 1024 {
        return Ok((serde_json::from_slice(bytes)?, digest()));
    }
    std::thread::scope(|scope| {
        let worker = std::thread::Builder::new().spawn_scoped(scope, digest);
        let fields = serde_json::from_slice(bytes);
        let hash = match worker {
            Ok(handle) => handle
                .join()
                .map_err(|_| anyhow::anyhow!("Notebook hashing failed"))?,
            Err(_) => digest(),
        };
        Ok((fields?, hash))
    })
}
