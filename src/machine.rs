use std::path::Path;

use crate::cpu::state::CpuState;
use crate::firmware::macho::{self, LoadedKernel};
use crate::memory::GuestMemory;

pub struct AppleTvMachine {
    pub model: String,
    pub board: String,
    pub ram_size: u64,
    pub cpu: CpuState,
    pub memory: GuestMemory,
    pub kernel: LoadedKernel,
    pub device_tree: Vec<u8>,
}

impl AppleTvMachine {
    pub fn initialize(firmware_path: &Path) -> Result<Self, String> {
        println!("[machine] Initializing Apple TV hardware model...");

        let device_tree_path = firmware_path.join("analysis/device-tree.json");

        let kernel_path = firmware_path.join("kernelcache.release.j42d.decompressed");

        let device_tree = std::fs::read(&device_tree_path)
            .map_err(|e| format!("Cannot load DeviceTree {}: {e}", device_tree_path.display()))?;

        println!("[machine] DeviceTree loaded ({} bytes)", device_tree.len());

        let kernel = macho::load_kernel(&kernel_path)
            .map_err(|e| format!("Cannot load ARM64 kernel: {e}"))?;

        println!("[machine] ARM64 Mach-O parsed");
        println!(
            "[machine] Loaded {} kernel segments",
            kernel.info.segments.len()
        );

        let cpu = kernel.initial_state.clone();
        let memory = GuestMemory::new();

        Ok(Self {
            model: "AppleTV5,3".to_string(),
            board: "J42dAP".to_string(),
            ram_size: 2 * 1024 * 1024 * 1024,
            cpu,
            memory,
            kernel,
            device_tree,
        })
    }

    pub fn report(&self) {
        println!();
        println!("========== APPLE TV MACHINE ==========");
        println!("Model:          {}", self.model);
        println!("Board:          {}", self.board);
        println!("RAM config:     {} MiB", self.ram_size / 1024 / 1024);
        println!("CPU:            ARM64");
        println!("CPU type:       0x{:08X}", self.kernel.info.cpu_type);
        println!("CPU subtype:    0x{:08X}", self.kernel.info.cpu_subtype);
        println!("Mach-O type:    {}", self.kernel.info.file_type);
        println!("Load commands:  {}", self.kernel.info.load_commands);
        println!("Mach-O flags:   0x{:08X}", self.kernel.info.flags);
        println!("DeviceTree:     {} bytes", self.device_tree.len());
        println!(
            "Mapped memory:  {} MiB",
            self.kernel.memory.allocated_bytes() / 1024 / 1024
        );

        println!();
        println!("========== INITIAL CPU STATE ==========");
        println!("PC:             0x{:016X}", self.cpu.pc);
        println!("SP:             0x{:016X}", self.cpu.sp);
        println!("CPSR:           0x{:08X}", self.cpu.cpsr);

        for index in 0..31 {
            println!("X{index:<2}:            0x{:016X}", self.cpu.x[index]);
        }

        println!();
        println!("========== KERNEL SEGMENTS ==========");

        for segment in &self.kernel.info.segments {
            println!(
                "{:<20} base=0x{:016X} size={:>8} KiB maxprot=0x{:X} initprot=0x{:X}",
                segment.name,
                segment.vmaddr,
                segment.vmsize / 1024,
                segment.maxprot,
                segment.initprot
            );
        }

        println!("=====================================");
        println!();
        println!("Machine initialized successfully.");
        println!("Kernel entry state loaded from LC_UNIXTHREAD.");
        println!("ARM64 instruction execution is not implemented yet.");
    }
}
