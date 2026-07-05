use std::fs;
use std::path::{Path, PathBuf};

use super::compressor::Compressor;
use crate::events::Hash;

pub struct ChunkStore {
    base_path: PathBuf,
    compressor: Compressor,
}

impl ChunkStore {
    pub fn open(path: &Path) -> Self {
        let base_path = path.join("chunks");
        fs::create_dir_all(&base_path).ok();

        Self {
            base_path,
            compressor: Compressor::new(),
        }
    }

    pub fn open_with_compression(path: &Path, compression_level: i32) -> Self {
        let base_path = path.join("chunks");
        fs::create_dir_all(&base_path).ok();

        Self {
            base_path,
            compressor: Compressor::with_level(compression_level),
        }
    }

    pub fn store(&self, data: &[u8]) -> Hash {
        let hash = blake3::hash(data);
        let hash_bytes = *hash.as_bytes();

        let compressed = self.compressor.compress(data).unwrap_or_else(|_| data.to_vec());

        let dir_name = hex::encode(&hash_bytes[..1]);
        let file_name = hex::encode(&hash_bytes);
        let dir_path = self.base_path.join(&dir_name);
        let file_path = dir_path.join(&file_name);

        if !file_path.exists() {
            fs::create_dir_all(&dir_path).ok();
            fs::write(&file_path, &compressed).ok();
        }

        hash_bytes
    }

    pub fn get(&self, hash: &Hash) -> Option<Vec<u8>> {
        let dir_name = hex::encode(&hash[..1]);
        let file_name = hex::encode(hash);
        let file_path = self.base_path.join(&dir_name).join(&file_name);

        if !file_path.exists() {
            return None;
        }

        let compressed = fs::read(&file_path).ok()?;
        self.decompress(&compressed).ok()
    }

    pub fn exists(&self, hash: &Hash) -> bool {
        let dir_name = hex::encode(&hash[..1]);
        let file_name = hex::encode(hash);
        let file_path = self.base_path.join(&dir_name).join(&file_name);
        file_path.exists()
    }

    fn decompress(&self, data: &[u8]) -> Result<Vec<u8>, std::io::Error> {
        self.compressor.decompress(data)
    }
}

impl Default for ChunkStore {
    fn default() -> Self {
        Self::open(Path::new("."))
    }
}
