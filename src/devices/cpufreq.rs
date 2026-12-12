use super::mmio::MmioDevice;

const PSINFO1_START: u64 = 0x68;
const PSINFO1_SIZE: usize = 8 * 8;

pub struct T7000ClusterPerformance {
    psinfo1: [Option<u8>; PSINFO1_SIZE],
}

impl T7000ClusterPerformance {
    pub fn new() -> Self {
        Self {
            psinfo1: [None; PSINFO1_SIZE],
        }
    }

    fn access_range(offset: u64, width: usize) -> Result<std::ops::Range<usize>, String> {
        if !matches!(width, 4 | 8) || offset % width as u64 != 0 {
            return Err(format!("unsupported access width/alignment: {width}"));
        }

        let start = offset
            .checked_sub(PSINFO1_START)
            .and_then(|offset| usize::try_from(offset).ok())
            .ok_or_else(|| format!("unmodeled register offset 0x{offset:X}"))?;
        let end = start
            .checked_add(width)
            .filter(|&end| end <= PSINFO1_SIZE)
            .ok_or_else(|| format!("unmodeled register offset 0x{offset:X}"))?;
        Ok(start..end)
    }
}

impl Default for T7000ClusterPerformance {
    fn default() -> Self {
        Self::new()
    }
}

impl MmioDevice for T7000ClusterPerformance {
    fn read(&mut self, offset: u64, width: usize) -> Result<u64, String> {
        let range = Self::access_range(offset, width)?;
        let mut value = 0;

        for (index, byte) in self.psinfo1[range].iter().enumerate() {
            value |= u64::from(byte.ok_or_else(|| {
                format!(
                    "PSINFO1 byte at offset 0x{:X} has not been initialized",
                    offset
                )
            })?) << (index * 8);
        }
        Ok(value)
    }

    fn write(&mut self, offset: u64, width: usize, value: u64) -> Result<(), String> {
        let range = Self::access_range(offset, width)?;
        for (index, byte) in self.psinfo1[range].iter_mut().enumerate() {
            *byte = Some((value >> (index * 8)) as u8);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{MmioDevice, T7000ClusterPerformance};

    #[test]
    fn observed_psinfo1_write_and_word_accesses_round_trip() {
        let mut device = T7000ClusterPerformance::new();
        device.write(0x68, 4, 0x80000).unwrap();
        device.write(0x6c, 4, 0).unwrap();
        assert_eq!(device.read(0x6c, 4).unwrap(), 0);
        assert_eq!(device.read(0x68, 8).unwrap(), 0x0000_0000_0008_0000);
    }

    #[test]
    fn uninitialized_psinfo1_is_not_assumed_to_be_zero() {
        let mut device = T7000ClusterPerformance::new();
        assert!(device.read(0x78, 8).is_err());
    }

    #[test]
    fn unrelated_registers_and_access_widths_are_rejected() {
        let mut device = T7000ClusterPerformance::new();
        assert!(device.write(0x20, 8, 0).is_err());
        assert!(device.write(0x68, 2, 0).is_err());
    }
}
