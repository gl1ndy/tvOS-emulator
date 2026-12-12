use std::fmt;

const VALID_ACCESS_WIDTHS: [usize; 4] = [1, 2, 4, 8];

pub trait MmioDevice {
    fn read(&mut self, offset: u64, width: usize) -> Result<u64, String>;
    fn write(&mut self, offset: u64, width: usize, value: u64) -> Result<(), String>;
}

struct MmioRegion {
    name: String,
    base: u64,
    size: u64,
    device: Box<dyn MmioDevice>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum MmioError {
    InvalidRegion {
        base: u64,
        size: u64,
    },
    Overlap {
        base: u64,
        size: u64,
    },
    InvalidWidth {
        address: u64,
        width: usize,
    },
    Unmapped(u64),
    OutOfRange {
        address: u64,
        width: usize,
    },
    DeviceAccess {
        device: String,
        address: u64,
        width: usize,
        reason: String,
    },
}

impl fmt::Display for MmioError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidRegion { base, size } => {
                write!(f, "Invalid MMIO region 0x{base:016X} size 0x{size:X}")
            }
            Self::Overlap { base, size } => {
                write!(f, "Overlapping MMIO region 0x{base:016X} size 0x{size:X}")
            }
            Self::InvalidWidth { address, width } => {
                write!(f, "Invalid MMIO width {width} at 0x{address:016X}")
            }
            Self::Unmapped(address) => {
                write!(f, "Unmapped MMIO address 0x{address:016X}")
            }
            Self::OutOfRange { address, width } => {
                write!(
                    f,
                    "MMIO access at 0x{address:016X} width {width} crosses region"
                )
            }
            Self::DeviceAccess {
                device,
                address,
                width,
                reason,
            } => write!(
                f,
                "{device} rejected MMIO access at 0x{address:016X} width {width}: {reason}"
            ),
        }
    }
}

impl std::error::Error for MmioError {}

#[derive(Default)]
pub struct MmioBus {
    regions: Vec<MmioRegion>,
}

impl MmioBus {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register_device(
        &mut self,
        name: impl Into<String>,
        base: u64,
        size: u64,
        device: impl MmioDevice + 'static,
    ) -> Result<(), MmioError> {
        let end = base
            .checked_add(size)
            .filter(|_| size != 0)
            .ok_or(MmioError::InvalidRegion { base, size })?;

        if self.regions.iter().any(|region| {
            let region_end = region.base + region.size;
            base < region_end && region.base < end
        }) {
            return Err(MmioError::Overlap { base, size });
        }

        self.regions.push(MmioRegion {
            name: name.into(),
            base,
            size,
            device: Box::new(device),
        });
        Ok(())
    }

    pub fn mappings(&self) -> Vec<(u64, u64)> {
        self.regions
            .iter()
            .map(|region| (region.base, region.size))
            .collect()
    }

    pub fn read(&mut self, address: u64, width: usize) -> Result<u64, MmioError> {
        self.validate_width(address, width)?;
        let region = self.region_for_access(address, width)?;
        let offset = address - region.base;

        region
            .device
            .read(offset, width)
            .map_err(|reason| MmioError::DeviceAccess {
                device: region.name.clone(),
                address,
                width,
                reason,
            })
    }

    pub fn write(&mut self, address: u64, width: usize, value: u64) -> Result<(), MmioError> {
        self.validate_width(address, width)?;
        let region = self.region_for_access(address, width)?;
        let offset = address - region.base;

        region
            .device
            .write(offset, width, value)
            .map_err(|reason| MmioError::DeviceAccess {
                device: region.name.clone(),
                address,
                width,
                reason,
            })
    }

    fn validate_width(&self, address: u64, width: usize) -> Result<(), MmioError> {
        if VALID_ACCESS_WIDTHS.contains(&width) {
            Ok(())
        } else {
            Err(MmioError::InvalidWidth { address, width })
        }
    }

    fn region_for_access(
        &mut self,
        address: u64,
        width: usize,
    ) -> Result<&mut MmioRegion, MmioError> {
        let end = address
            .checked_add(width as u64)
            .ok_or(MmioError::OutOfRange { address, width })?;

        let region = self
            .regions
            .iter_mut()
            .find(|region| address >= region.base && address < region.base + region.size)
            .ok_or(MmioError::Unmapped(address))?;

        if end > region.base + region.size {
            return Err(MmioError::OutOfRange { address, width });
        }
        Ok(region)
    }
}

#[cfg(test)]
mod tests {
    use super::{MmioBus, MmioDevice, MmioError};

    struct ByteRegisters {
        bytes: [Option<u8>; 16],
    }

    impl ByteRegisters {
        fn new() -> Self {
            Self { bytes: [None; 16] }
        }
    }

    impl MmioDevice for ByteRegisters {
        fn read(&mut self, offset: u64, width: usize) -> Result<u64, String> {
            let start = usize::try_from(offset).map_err(|_| "offset too large")?;
            let end = start.checked_add(width).ok_or("offset overflow")?;
            let bytes = self.bytes.get(start..end).ok_or("register out of range")?;

            let mut value = 0;
            for (index, byte) in bytes.iter().enumerate() {
                value |= u64::from(byte.ok_or("uninitialized register byte")?) << (index * 8);
            }
            Ok(value)
        }

        fn write(&mut self, offset: u64, width: usize, value: u64) -> Result<(), String> {
            let start = usize::try_from(offset).map_err(|_| "offset too large")?;
            let end = start.checked_add(width).ok_or("offset overflow")?;
            let bytes = self
                .bytes
                .get_mut(start..end)
                .ok_or("register out of range")?;

            for (index, byte) in bytes.iter_mut().enumerate() {
                *byte = Some((value >> (index * 8)) as u8);
            }
            Ok(())
        }
    }

    #[test]
    fn bus_routes_accesses_and_does_not_invent_uninitialized_values() {
        let mut bus = MmioBus::new();
        bus.register_device("test", 0x1000, 0x1000, ByteRegisters::new())
            .unwrap();

        bus.write(0x1008, 8, 0x1234_5678_9abc_def0).unwrap();
        assert_eq!(bus.read(0x1008, 4).unwrap(), 0x9abc_def0);
        assert_eq!(bus.read(0x100c, 4).unwrap(), 0x1234_5678);
        assert!(matches!(
            bus.read(0x1010, 4),
            Err(MmioError::DeviceAccess { .. })
        ));
        assert!(matches!(bus.read(0x3000, 4), Err(MmioError::Unmapped(_))));
    }

    #[test]
    fn bus_rejects_overlapping_device_ranges() {
        let mut bus = MmioBus::new();
        bus.register_device("first", 0x1000, 0x1000, ByteRegisters::new())
            .unwrap();
        assert!(matches!(
            bus.register_device("overlap", 0x1800, 0x1000, ByteRegisters::new()),
            Err(MmioError::Overlap { .. })
        ));
    }
}
