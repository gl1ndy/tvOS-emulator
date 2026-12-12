use std::fmt;

const MAX_SEGMENT_SIZE: u64 = 512 * 1024 * 1024;
const MAX_TOTAL_SIZE: u64 = 1024 * 1024 * 1024;

#[derive(Debug)]
pub struct MemoryRegion {
    pub name: String,
    pub base: u64,
    pub data: Vec<u8>,
}

#[derive(Debug, Default)]
pub struct GuestMemory {
    regions: Vec<MemoryRegion>,
    allocated: u64,
}

#[derive(Debug)]
pub enum MemoryError {
    TooLarge(String),
    Overlap(String),
    Unmapped(u64),
    InvalidRange,
}

impl fmt::Display for MemoryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge(s) => write!(f, "Memory allocation too large: {s}"),
            Self::Overlap(s) => write!(f, "Memory region overlap: {s}"),
            Self::Unmapped(a) => write!(f, "Unmapped guest address: 0x{a:016X}"),
            Self::InvalidRange => write!(f, "Invalid guest memory range"),
        }
    }
}

impl std::error::Error for MemoryError {}

impl GuestMemory {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn map(
        &mut self,
        name: String,
        base: u64,
        size: u64,
        initial_data: &[u8],
    ) -> Result<(), MemoryError> {
        if size == 0 || size > MAX_SEGMENT_SIZE {
            return Err(MemoryError::TooLarge(name));
        }

        if initial_data.len() as u64 > size {
            return Err(MemoryError::InvalidRange);
        }

        let end = base.checked_add(size).ok_or(MemoryError::InvalidRange)?;

        if self
            .allocated
            .checked_add(size)
            .filter(|&v| v <= MAX_TOTAL_SIZE)
            .is_none()
        {
            return Err(MemoryError::TooLarge(name));
        }

        for region in &self.regions {
            let other_end = region.base + region.data.len() as u64;

            if base < other_end && region.base < end {
                return Err(MemoryError::Overlap(name));
            }
        }

        let mut data = vec![0; size as usize];
        data[..initial_data.len()].copy_from_slice(initial_data);

        self.allocated += size;

        self.regions.push(MemoryRegion { name, base, data });

        Ok(())
    }

    pub fn read(&self, address: u64, output: &mut [u8]) -> Result<(), MemoryError> {
        let region = self
            .regions
            .iter()
            .find(|r| address >= r.base && address < r.base + r.data.len() as u64)
            .ok_or(MemoryError::Unmapped(address))?;

        let offset =
            usize::try_from(address - region.base).map_err(|_| MemoryError::InvalidRange)?;

        let end = offset
            .checked_add(output.len())
            .ok_or(MemoryError::InvalidRange)?;

        let source = region
            .data
            .get(offset..end)
            .ok_or(MemoryError::InvalidRange)?;

        output.copy_from_slice(source);
        Ok(())
    }

    pub fn write(&mut self, address: u64, input: &[u8]) -> Result<(), MemoryError> {
        let region = self
            .regions
            .iter_mut()
            .find(|r| address >= r.base && address < r.base + r.data.len() as u64)
            .ok_or(MemoryError::Unmapped(address))?;

        let offset =
            usize::try_from(address - region.base).map_err(|_| MemoryError::InvalidRange)?;

        let end = offset
            .checked_add(input.len())
            .ok_or(MemoryError::InvalidRange)?;

        let target = region
            .data
            .get_mut(offset..end)
            .ok_or(MemoryError::InvalidRange)?;

        target.copy_from_slice(input);
        Ok(())
    }

    pub fn regions(&self) -> &[MemoryRegion] {
        &self.regions
    }

    pub fn allocated_bytes(&self) -> u64 {
        self.allocated
    }
}
