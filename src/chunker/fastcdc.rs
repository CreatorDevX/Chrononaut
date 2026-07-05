pub struct Chunker {
    min_size: usize,
    avg_size: usize,
    max_size: usize,
}

impl Chunker {
    pub fn new(min_size: usize, avg_size: usize, max_size: usize) -> Self {
        Self {
            min_size,
            avg_size,
            max_size,
        }
    }

    pub fn default() -> Self {
        Self::new(2048, 16384, 65536)
    }

    pub fn chunk(&self, data: &[u8]) -> Vec<Chunk> {
        let mut chunks = Vec::new();
        let mut offset = 0;

        while offset < data.len() {
            let remaining = &data[offset..];
            let chunk_size = self.find_boundary(remaining);

            let chunk_data = &data[offset..offset + chunk_size];
            let hash = blake3::hash(chunk_data);

            chunks.push(Chunk {
                offset: offset as u64,
                len: chunk_size as u64,
                hash: *hash.as_bytes(),
            });

            offset += chunk_size;
        }

        chunks
    }

    fn find_boundary(&self, data: &[u8]) -> usize {
        if data.len() <= self.min_size {
            return data.len();
        }

        let mut hash: u32 = 0;
        let mask_nc_level = self.create_mask(self.min_size + (self.avg_size - self.min_size) / 4);
        let mask_max = self.create_mask(self.max_size);

        for i in self.min_size..data.len().min(self.max_size) {
            hash = hash.wrapping_mul(31).wrapping_add(data[i] as u32);

            if i < self.avg_size {
                if (hash & mask_nc_level) == 0 {
                    return i + 1;
                }
            } else {
                if (hash & mask_max) == 0 {
                    return i + 1;
                }
            }
        }

        data.len().min(self.max_size)
    }

    fn create_mask(&self, target: usize) -> u32 {
        let mut mask = 1u32;
        while (mask as usize) < target {
            mask = (mask << 1) | 1;
        }
        mask >> 1
    }
}

#[derive(Debug, Clone)]
pub struct Chunk {
    pub offset: u64,
    pub len: u64,
    pub hash: [u8; 32],
}
