//! What wgpu's allocator holds of the graphics card's and the mappable memory: blocks taken from the driver
//! against what lives in them, from `Device::generate_allocator_report`. Read with the texture gauge
//! ([`crate::textures`]); counters `gpu_memory/{reserved_mib,used_mib}`, log line `gpu.memory:`.
//!
//! The driver's own number (`nvidia-smi`) counts blocks, not what lives in them: a block goes back only when
//! it is empty, so after a load much of it can be held for nothing (BG-537).

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::ops::Range;

/// How many of the largest names the log line lists.
const NAMES: usize = 10; // tunables: const (length of a log line)
/// A new line only when the blocks changed by more than this.
const PRINT_BYTES: u64 = 64 << 20; // tunables: const (log noise)

/// One reading, bytes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GpuMemory {
    pub reserved: u64,
    pub used: u64,
    pub blocks: usize,
    /// Blocks less than a quarter full, and what they hold unused.
    pub sparse: (usize, u64),
    /// Blocks in which an upload waits (wgpu's staging buffers), their size, and the uploads' own bytes.
    pub staging: (usize, u64, u64),
    /// Bytes and count per name, largest first.
    pub names: Vec<(String, u64, usize)>,
}

impl GpuMemory {
    /// `blocks`: size and allocations of each; `allocation`: name and size of one.
    pub fn of<'a>(blocks: impl Iterator<Item = (u64, Range<usize>)>, allocation: impl Fn(usize) -> (&'a str, u64)) -> Self {
        let mut m = Self::default();
        let mut names: BTreeMap<&str, (u64, usize)> = BTreeMap::new();
        for (size, range) in blocks {
            let (mut used, mut staged) = (0, 0);
            for (name, bytes) in range.map(&allocation) {
                used += bytes;
                if name.contains("Staging") {
                    staged += bytes;
                }
                let n = names.entry(name).or_default();
                *n = (n.0 + bytes, n.1 + 1);
            }
            m.blocks += 1;
            m.reserved += size;
            m.used += used;
            if used * 4 < size {
                m.sparse = (m.sparse.0 + 1, m.sparse.1 + size - used);
            }
            if staged > 0 {
                m.staging = (m.staging.0 + 1, m.staging.1 + size, m.staging.2 + staged);
            }
        }
        m.names = names.into_iter().map(|(n, (bytes, count))| (n.to_owned(), bytes, count)).collect();
        m.names.sort_by_key(|&(_, bytes, _)| std::cmp::Reverse(bytes));
        m
    }

    pub fn differs(&self, printed: &Self) -> bool {
        self.reserved.abs_diff(printed.reserved) > PRINT_BYTES
    }

    pub fn line(&self) -> String {
        let mib = |b: u64| b >> 20;
        let mut line = format!(
            "gpu.memory: {} MiB in {} blocks, {} MiB of it used; under a quarter full: {} blocks, {} MiB unused; uploads: {} MiB in {} blocks of {} MiB; largest:",
            mib(self.reserved),
            self.blocks,
            mib(self.used),
            self.sparse.0,
            mib(self.sparse.1),
            mib(self.staging.2),
            self.staging.0,
            mib(self.staging.1),
        );
        for (name, bytes, count) in self.names.iter().take(NAMES) {
            let _ = write!(line, " {name} {} MiB ({count}),", mib(*bytes));
        }
        line.trim_end_matches(',').to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_are_told_from_what_lives_in_them() {
        const MIB: u64 = 1 << 20;
        let all = [("a texture", 200 * MIB), ("(wgpu internal) Staging", 8 * MIB), ("a texture", 4 * MIB)];
        let blocks = [(256 * MIB, 0..1), (128 * MIB, 1..3), (64 * MIB, 3..3)];
        let m = GpuMemory::of(blocks.into_iter(), |i| all[i]);
        assert_eq!((m.reserved, m.used, m.blocks), (448 * MIB, 212 * MIB, 3));
        assert_eq!(m.sparse, (2, 180 * MIB), "the mostly empty and the empty block");
        assert_eq!(m.staging, (1, 128 * MIB, 8 * MIB));
        assert_eq!(m.names[0], ("a texture".to_owned(), 204 * MIB, 2));
        assert!(m.differs(&GpuMemory::default()) && !m.differs(&m));
        assert!(m.line().starts_with("gpu.memory: 448 MiB in 3 blocks, 212 MiB of it used"));
    }
}
