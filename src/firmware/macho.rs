use std::fs;
use std::path::Path;

use crate::cpu::state::CpuState;
use crate::memory::{GuestMemory, MemoryError};

const MH_MAGIC_64: u32 = 0xFEEDFACF;
const CPU_TYPE_ARM64: u32 = 0x0100000C;

const LC_SEGMENT_64: u32 = 0x19;
const LC_UNIXTHREAD: u32 = 0x05;

const ARM_THREAD_STATE64: u32 = 6;
const ARM_THREAD_STATE64_COUNT: u32 = 68;

#[derive(Debug, Clone)]
pub struct MachOSegment {
    pub name: String,
    pub vmaddr: u64,
    pub vmsize: u64,
    pub fileoff: u64,
    pub filesize: u64,
    pub maxprot: u32,
    pub initprot: u32,
}

#[derive(Debug)]
pub struct MachOInfo {
    pub cpu_type: u32,
    pub cpu_subtype: u32,
    pub file_type: u32,
    pub load_commands: u32,
    pub flags: u32,
    pub segments: Vec<MachOSegment>,
}

#[derive(Debug)]
pub struct LoadedKernel {
    pub info: MachOInfo,
    pub memory: GuestMemory,
    pub initial_state: CpuState,
}

fn read_u32(data: &[u8], offset: usize) -> Result<u32, String> {
    let end = offset
        .checked_add(4)
        .ok_or("Integer overflow reading u32")?;

    let bytes = data
        .get(offset..end)
        .ok_or("Unexpected end of Mach-O data")?;

    Ok(u32::from_le_bytes(bytes.try_into().unwrap()))
}

fn read_u64(data: &[u8], offset: usize) -> Result<u64, String> {
    let end = offset
        .checked_add(8)
        .ok_or("Integer overflow reading u64")?;

    let bytes = data
        .get(offset..end)
        .ok_or("Unexpected end of Mach-O data")?;

    Ok(u64::from_le_bytes(bytes.try_into().unwrap()))
}

fn read_name(data: &[u8]) -> String {
    let end = data.iter().position(|&b| b == 0).unwrap_or(data.len());

    String::from_utf8_lossy(&data[..end]).into_owned()
}

fn parse_arm64_thread_state(
    data: &[u8],
    command_offset: usize,
    command_size: usize,
) -> Result<CpuState, String> {
    if command_size < 288 {
        return Err("LC_UNIXTHREAD is too short for ARM_THREAD_STATE64".into());
    }

    let flavor = read_u32(data, command_offset + 8)?;
    let count = read_u32(data, command_offset + 12)?;

    if flavor != ARM_THREAD_STATE64 {
        return Err(format!("Unsupported thread state flavor: {flavor}"));
    }

    if count != ARM_THREAD_STATE64_COUNT {
        return Err(format!("Unexpected ARM_THREAD_STATE64 count: {count}"));
    }

    let state = command_offset + 16;
    let mut cpu = CpuState::new();

    // x0-x28
    for index in 0..29 {
        cpu.x[index] = read_u64(data, state + index * 8)?;
    }

    // ARM_THREAD_STATE64 stores FP and LR separately.
    cpu.x[29] = read_u64(data, state + 29 * 8)?;
    cpu.x[30] = read_u64(data, state + 30 * 8)?;

    cpu.sp = read_u64(data, state + 31 * 8)?;
    cpu.pc = read_u64(data, state + 32 * 8)?;
    cpu.cpsr = read_u32(data, state + 33 * 8)? as u64;

    if cpu.pc == 0 {
        return Err("Kernel thread state contains a zero PC".into());
    }

    Ok(cpu)
}

pub fn load_kernel(path: &Path) -> Result<LoadedKernel, String> {
    let data = fs::read(path).map_err(|e| format!("Cannot read kernel: {e}"))?;

    if data.len() < 32 {
        return Err("Mach-O header is truncated".into());
    }

    if read_u32(&data, 0)? != MH_MAGIC_64 {
        return Err("Not a little-endian 64-bit Mach-O file".into());
    }

    let cpu_type = read_u32(&data, 4)?;
    let cpu_subtype = read_u32(&data, 8)?;
    let file_type = read_u32(&data, 12)?;
    let ncmds = read_u32(&data, 16)?;
    let sizeofcmds = read_u32(&data, 20)?;
    let flags = read_u32(&data, 24)?;

    if cpu_type != CPU_TYPE_ARM64 {
        return Err(format!("Expected ARM64, got 0x{cpu_type:08X}"));
    }

    let commands_start = 32usize;
    let commands_end = commands_start
        .checked_add(sizeofcmds as usize)
        .filter(|&end| end <= data.len())
        .ok_or("Mach-O load command table is out of bounds")?;

    let mut offset = commands_start;
    let mut segments = Vec::new();
    let mut initial_state: Option<CpuState> = None;

    for index in 0..ncmds {
        let header_end = offset
            .checked_add(8)
            .ok_or("Load command offset overflow")?;

        if header_end > commands_end {
            return Err(format!("Load command {index} is truncated"));
        }

        let command = read_u32(&data, offset)?;
        let command_size = read_u32(&data, offset + 4)? as usize;

        let command_end = offset
            .checked_add(command_size)
            .filter(|&end| command_size >= 8 && end <= commands_end)
            .ok_or_else(|| format!("Invalid load command {index} size"))?;

        match command {
            LC_SEGMENT_64 => {
                if command_size < 72 {
                    return Err("LC_SEGMENT_64 is shorter than 72 bytes".into());
                }

                let name = read_name(&data[offset + 8..offset + 24]);

                let segment = MachOSegment {
                    name,
                    vmaddr: read_u64(&data, offset + 24)?,
                    vmsize: read_u64(&data, offset + 32)?,
                    fileoff: read_u64(&data, offset + 40)?,
                    filesize: read_u64(&data, offset + 48)?,
                    maxprot: read_u32(&data, offset + 56)?,
                    initprot: read_u32(&data, offset + 60)?,
                };

                if segment.filesize > segment.vmsize {
                    return Err(format!("{}: filesize exceeds vmsize", segment.name));
                }

                let file_end = segment
                    .fileoff
                    .checked_add(segment.filesize)
                    .filter(|&end| end <= data.len() as u64)
                    .ok_or_else(|| format!("{}: file range is out of bounds", segment.name))?;

                segments.push(segment);
                let _ = file_end;
            }

            LC_UNIXTHREAD => {
                if initial_state.is_some() {
                    return Err("Multiple LC_UNIXTHREAD commands found".into());
                }

                initial_state = Some(parse_arm64_thread_state(&data, offset, command_size)?);
            }

            _ => {}
        }

        offset = command_end;
    }

    if offset != commands_end {
        return Err("Load command table size does not match parsed commands".into());
    }

    let initial_state = initial_state.ok_or("Kernel has no supported LC_UNIXTHREAD entry state")?;

    let info = MachOInfo {
        cpu_type,
        cpu_subtype,
        file_type,
        load_commands: ncmds,
        flags,
        segments,
    };

    let mut memory = GuestMemory::new();

    for segment in &info.segments {
        if segment.name == "__PAGEZERO" || segment.vmsize == 0 {
            continue;
        }

        let start =
            usize::try_from(segment.fileoff).map_err(|_| "Segment file offset is too large")?;

        let file_size =
            usize::try_from(segment.filesize).map_err(|_| "Segment file size is too large")?;

        let end = start
            .checked_add(file_size)
            .ok_or("Segment file range overflow")?;

        let payload = data
            .get(start..end)
            .ok_or_else(|| format!("Cannot read segment {}", segment.name))?;

        memory
            .map(
                segment.name.clone(),
                segment.vmaddr,
                segment.vmsize,
                payload,
            )
            .map_err(|e: MemoryError| format!("Cannot map segment {}: {e}", segment.name))?;
    }

    Ok(LoadedKernel {
        info,
        memory,
        initial_state,
    })
}
