use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::error::Error;
use std::path::Path;
use std::rc::Rc;

use crate::devices::cpufreq::T7000ClusterPerformance;
use crate::devices::mmio::{MmioBus, MmioError};
use unicorn_engine::unicorn_const::HookType;
use unicorn_engine::unicorn_const::{Arm64Insn, RegisterARM64, RegisterARM64CP};
use unicorn_engine::{Arch, Mode, Prot, Unicorn};

const LLB_BASE: u64 = 0x180380000;
const T7000_CPUFREQ_BASE: u64 = 0x202220000;
const T7000_CPUFREQ_SIZE: u64 = 0x1000;

const RAM_BASE: u64 = 0x1801FE000;
const RAM_SIZE: u64 = 0x202000;

const LLB_POST_RELOCATION: u64 = LLB_BASE + 0x154;
const LLB_MAIN: u64 = LLB_BASE + 0x7F0;

const MAX_INSTRUCTIONS: usize = 200_000;
const TRACE_LIMIT: usize = 64;

// AArch64 PSTATE mode values:
// EL3h = 0b1101, DAIF masked.
const INITIAL_PSTATE_EL3H: u64 = 0x3CD;

// Unicorn 2.1.5 exposes these EL3 registers in state APIs but traps their
// guest MSR encodings, so preserve register state and advance one A64 instruction.
fn emulate_el3_sysreg_write<D>(
    cpu: &mut Unicorn<'_, D>,
    source: RegisterARM64,
    sysreg: &RegisterARM64CP,
) -> bool {
    let encoding = (sysreg.op0, sysreg.op1, sysreg.crn, sysreg.crm, sysreg.op2);
    let Ok(value) = cpu.reg_read(source) else {
        return false;
    };

    match encoding {
        (3, 4, 4, 1, 0) => {
            if cpu.reg_write(RegisterARM64::SP_EL1, value).is_err() {
                return false;
            }
        }
        (3, 6, 12, 0, 0) | (3, 6, 1, 1, 0) => {
            let compat_register = RegisterARM64CP::new()
                .op0(sysreg.op0)
                .op1(sysreg.op1)
                .crn(sysreg.crn)
                .crm(sysreg.crm)
                .op2(sysreg.op2)
                .val(value);
            if cpu.reg_write_arm64_coproc(&compat_register).is_err() {
                return false;
            }
        }
        _ => return false,
    }

    let Ok(pc) = cpu.reg_read(RegisterARM64::PC) else {
        return false;
    };
    cpu.set_pc(pc + 4).is_ok()
}

fn stop_on_mmio_error<D>(
    cpu: &mut Unicorn<'_, D>,
    fault: &Rc<RefCell<Option<String>>>,
    operation: &str,
    address: u64,
    error: MmioError,
) {
    let pc = match cpu.reg_read(RegisterARM64::PC) {
        Ok(pc) => format!("0x{pc:016X}"),
        Err(read_error) => format!("unavailable ({read_error})"),
    };
    let stop_error = cpu.emu_stop().err().map(|error| error.to_string());
    let mut message = format!("{operation} at 0x{address:016X}, PC {pc}: {error}");
    if let Some(stop_error) = stop_error {
        message.push_str(&format!("; failed to stop Unicorn: {stop_error}"));
    }

    let mut recorded_fault = fault.borrow_mut();
    if recorded_fault.is_none() {
        *recorded_fault = Some(message);
    }
}

pub fn run() -> Result<(), Box<dyn Error>> {
    println!("==============================================");
    println!("       FULL tvOS EMULATOR - ARM64 BOOT");
    println!("==============================================");
    println!();

    let llb_path = Path::new("../tvOS-26.6/Firmware/all_flash/LLB.j42d.RELEASE.payload");

    println!("[BOOT] Target: AppleTV5,3 / J42dAP");
    println!("[CPU] Initializing ARM64 execution engine...");

    let mut cpu = Unicorn::new(Arch::ARM64, Mode::LITTLE_ENDIAN)?;

    println!("[CPU] ARM64 engine initialized.");

    // --------------------------------------------------
    // Guest RAM
    // --------------------------------------------------

    println!("[RAM] Mapping guest memory...");

    cpu.mem_map(RAM_BASE, RAM_SIZE, Prot::ALL)?;

    println!("[RAM] 0x{:016X} - 0x{:016X}", RAM_BASE, RAM_BASE + RAM_SIZE);

    let mmio_bus = Rc::new(RefCell::new(MmioBus::new()));
    mmio_bus.borrow_mut().register_device(
        "T7000 cluster performance controller",
        T7000_CPUFREQ_BASE,
        T7000_CPUFREQ_SIZE,
        T7000ClusterPerformance::new(),
    )?;
    let mmio_fault = Rc::new(RefCell::new(None));

    for (base, size) in mmio_bus.borrow().mappings() {
        let read_bus = Rc::clone(&mmio_bus);
        let read_fault = Rc::clone(&mmio_fault);
        let write_bus = Rc::clone(&mmio_bus);
        let write_fault = Rc::clone(&mmio_fault);

        cpu.mmio_map(
            base,
            size,
            Some(move |uc: &mut Unicorn<'_, ()>, offset, width| {
                let address = base + offset;
                match read_bus.borrow_mut().read(address, width) {
                    Ok(value) => {
                        println!("[MMIO] R{} 0x{address:016X} -> 0x{value:016X}", width * 8);
                        value
                    }
                    Err(error) => {
                        println!("[MMIO] Read rejected at 0x{address:016X}: {error}");
                        stop_on_mmio_error(uc, &read_fault, "read", address, error);
                        0
                    }
                }
            }),
            Some(move |uc: &mut Unicorn<'_, ()>, offset, width, value| {
                let address = base + offset;
                match write_bus.borrow_mut().write(address, width, value) {
                    Ok(()) => println!("[MMIO] W{} 0x{address:016X} <- 0x{value:016X}", width * 8),
                    Err(error) => {
                        println!("[MMIO] Write rejected at 0x{address:016X}: {error}");
                        stop_on_mmio_error(uc, &write_fault, "write", address, error);
                    }
                }
            }),
        )?;
    }
    println!(
        "[MMIO] Registered T7000 cluster performance controller at 0x{T7000_CPUFREQ_BASE:016X} (provisional PSINFO1 table model)"
    );

    // --------------------------------------------------
    // Load LLB
    // --------------------------------------------------

    println!("[LLB] Reading Apple bootloader...");

    let llb = std::fs::read(llb_path)?;

    println!("[LLB] Image size: {} bytes", llb.len());
    println!("[LLB] Loading at 0x{:016X}", LLB_BASE);

    cpu.mem_write(LLB_BASE, &llb)?;

    println!("[LLB] Image loaded.");

    // --------------------------------------------------
    // Initial CPU state
    // --------------------------------------------------

    // The LLB code configures EL3 registers and executes
    // ERET to enter EL1. Start in EL3h for this experiment.
    cpu.reg_write(RegisterARM64::PSTATE, INITIAL_PSTATE_EL3H)?;

    println!("[CPU] Initial PSTATE: 0x{:016X}", INITIAL_PSTATE_EL3H);

    println!("[CPU] Initial exception level: EL3h");
    println!("[BOOT] Starting at post-relocation LLB entry.");
    println!("[BOOT] PC = 0x{:016X}", LLB_POST_RELOCATION);
    println!();

    // --------------------------------------------------
    // Instruction history
    // --------------------------------------------------

    let recent = Rc::new(RefCell::new(VecDeque::<(u64, Vec<u8>)>::with_capacity(
        TRACE_LIMIT,
    )));

    let trace = Rc::clone(&recent);

    cpu.add_code_hook(
        LLB_BASE,
        LLB_BASE + llb.len() as u64,
        move |uc, address, size| {
            let bytes = uc
                .mem_read_as_vec(address, size as usize)
                .unwrap_or_default();

            let mut history = trace.borrow_mut();

            if history.len() >= TRACE_LIMIT {
                history.pop_front();
            }

            history.push_back((address, bytes));
        },
    )?;

    cpu.add_mem_hook(
        HookType::MEM_UNMAPPED,
        1,
        0,
        |_, access, address, size, _| {
            println!("[MEM] Unmapped {access:?} at 0x{address:016X} (size {size})");
            false
        },
    )?;

    let compat_sysreg_writes = Rc::new(Cell::new(0usize));
    let write_count = Rc::clone(&compat_sysreg_writes);
    cpu.add_insn_sys_hook_arm64(
        Arm64Insn::UC_ARM64_INS_MSR,
        1,
        0,
        move |uc, source, sysreg| {
            if !emulate_el3_sysreg_write(uc, source, sysreg) {
                return false;
            }
            write_count.set(write_count.get() + 1);
            true
        },
    )?;

    // --------------------------------------------------
    // Execute LLB
    // --------------------------------------------------

    println!("--------------- LLB EXECUTION ---------------");

    let execution = cpu.emu_start(LLB_POST_RELOCATION, 0, 0, MAX_INSTRUCTIONS);

    println!();
    println!("--------------- EXECUTION RESULT ---------------");

    // --------------------------------------------------
    // CPU state
    // --------------------------------------------------

    let pc = cpu.reg_read(RegisterARM64::PC)?;
    let sp = cpu.reg_read(RegisterARM64::SP)?;
    let pstate = cpu.reg_read(RegisterARM64::PSTATE)?;

    let current_el = match pstate & 0xF {
        0x0 => "EL0t",
        0x4 => "EL1t",
        0x5 => "EL1h",
        0x8 => "EL2t",
        0x9 => "EL2h",
        0xC => "EL3t",
        0xD => "EL3h",
        _ => "Unknown",
    };

    // --------------------------------------------------
    // System register state
    // --------------------------------------------------

    println!();
    println!("--------------- SYSTEM REGISTER STATE ---------------");

    println!(
        "[SYSREG] EL3 system-register compatibility writes: {}",
        compat_sysreg_writes.get()
    );
    println!(
        "[SYSREG] SP_EL1:   0x{:016X}",
        cpu.reg_read(RegisterARM64::SP_EL1)?
    );
    println!(
        "[SYSREG] VBAR_EL3: 0x{:016X}",
        cpu.reg_read(RegisterARM64::VBAR_EL3)?
    );
    println!(
        "[SYSREG] ELR_EL3:  0x{:016X}",
        cpu.reg_read(RegisterARM64::ELR_EL3)?
    );
    let mut spsr_el3 = RegisterARM64CP::new().op0(3).op1(6).crn(4).crm(0).op2(0);
    cpu.reg_read_arm64_coproc(&mut spsr_el3)?;
    println!("[SYSREG] SPSR_EL3: 0x{:016X}", spsr_el3.val);
    println!(
        "[SYSREG] ESR_EL3:  0x{:016X}",
        cpu.reg_read(RegisterARM64::ESR_EL3)?
    );

    // --------------------------------------------------
    // Last instructions
    // --------------------------------------------------

    println!();
    println!("--------------- LAST INSTRUCTIONS ---------------");

    for (address, bytes) in recent.borrow().iter() {
        let encoded = bytes
            .iter()
            .map(|byte| format!("{byte:02X}"))
            .collect::<Vec<_>>()
            .join(" ");

        println!("[TRACE] 0x{:016X}  {}", address, encoded);
    }

    // --------------------------------------------------
    // Extended registers
    // --------------------------------------------------

    println!();
    println!("--------------- EXTENDED REGISTERS ---------------");

    let extended_registers = [
        RegisterARM64::X8,
        RegisterARM64::X9,
        RegisterARM64::X10,
        RegisterARM64::X11,
        RegisterARM64::X12,
        RegisterARM64::X13,
        RegisterARM64::X14,
        RegisterARM64::X15,
        RegisterARM64::X16,
        RegisterARM64::X17,
        RegisterARM64::X18,
        RegisterARM64::X19,
        RegisterARM64::X20,
        RegisterARM64::X21,
        RegisterARM64::X22,
        RegisterARM64::X23,
        RegisterARM64::X24,
        RegisterARM64::X25,
        RegisterARM64::X26,
        RegisterARM64::X27,
        RegisterARM64::X28,
        RegisterARM64::X29,
        RegisterARM64::X30,
    ];

    for (index, register) in extended_registers.iter().enumerate() {
        println!("[CPU] X{}: 0x{:016X}", index + 8, cpu.reg_read(*register)?);
    }

    println!();
    println!("[CPU] PC:     0x{:016X}", pc);
    println!("[CPU] SP:     0x{:016X}", sp);
    println!("[CPU] PSTATE: 0x{:016X}", pstate);
    println!("[CPU] Current EL: {}", current_el);

    if let Some(fault) = mmio_fault.borrow_mut().take() {
        println!();
        println!("[HALT] MMIO device fault: {fault}");
        println!("[HALT] Current PC: 0x{pc:016X}");
        println!("[HALT] Current exception level: {current_el}");
        println!();
        println!("==============================================");
        return Err(Box::new(std::io::Error::other(fault)));
    }

    for index in 0..8 {
        let register = match index {
            0 => RegisterARM64::X0,
            1 => RegisterARM64::X1,
            2 => RegisterARM64::X2,
            3 => RegisterARM64::X3,
            4 => RegisterARM64::X4,
            5 => RegisterARM64::X5,
            6 => RegisterARM64::X6,
            _ => RegisterARM64::X7,
        };

        println!("[CPU] X{}: 0x{:016X}", index, cpu.reg_read(register)?);
    }

    // --------------------------------------------------
    // Execution result
    // --------------------------------------------------

    match execution {
        Ok(()) => {
            println!();
            println!("[STOP] Execution stopped without an engine error.");

            println!("[STOP] Instruction limit: {}", MAX_INSTRUCTIONS);

            if pc >= LLB_MAIN && pc < LLB_BASE + llb.len() as u64 {
                println!("[LLB] CPU reached the main LLB image region.");
            }
        }

        Err(error) => {
            println!();
            println!("[HALT] CPU execution stopped.");
            println!("[HALT] Reason: {:?}", error);

            println!("[HALT] Faulting/current PC: 0x{:016X}", pc);

            println!("[HALT] Current exception level: {}", current_el);
            println!();
            println!("==============================================");
            return Err(Box::new(error));
        }
    }

    println!();
    println!("==============================================");

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{INITIAL_PSTATE_EL3H, emulate_el3_sysreg_write};
    use unicorn_engine::unicorn_const::RegisterARM64CP;
    use unicorn_engine::unicorn_const::{Arm64Insn, RegisterARM64};
    use unicorn_engine::{Arch, Mode, Prot, Unicorn};

    #[test]
    fn arm64_el3_system_register_compatibility_updates_architectural_state() {
        let mut cpu = Unicorn::new(Arch::ARM64, Mode::LITTLE_ENDIAN).unwrap();
        cpu.mem_map(0x1000, 0x1000, Prot::ALL).unwrap();
        cpu.mem_write(
            0x1000,
            &[
                0x00, 0x41, 0x1c, 0xd5, // msr sp_el1, x0
                0x01, 0xc0, 0x1e, 0xd5, // msr vbar_el3, x1
                0x02, 0x11, 0x1e, 0xd5, // msr scr_el3, x2
            ],
        )
        .unwrap();
        cpu.reg_write(RegisterARM64::PSTATE, INITIAL_PSTATE_EL3H)
            .unwrap();
        cpu.reg_write(RegisterARM64::X0, 0x1803_fd000).unwrap();
        cpu.reg_write(RegisterARM64::X1, 0x1801_ff000).unwrap();
        cpu.reg_write(RegisterARM64::X2, 0x400).unwrap();
        cpu.add_insn_sys_hook_arm64(Arm64Insn::UC_ARM64_INS_MSR, 1, 0, emulate_el3_sysreg_write)
            .unwrap();

        cpu.emu_start(0x1000, 0x1004, 0, 0).unwrap();
        cpu.emu_start(0x1004, 0x1008, 0, 0).unwrap();
        let result = cpu.emu_start(0x1008, 0x100c, 0, 0);
        assert!(
            result.is_ok(),
            "SCR_EL3 MSR failed: {result:?}, PC={:#x}, PSTATE={:#x}, ESR_EL3={:#x}",
            cpu.reg_read(RegisterARM64::PC).unwrap(),
            cpu.reg_read(RegisterARM64::PSTATE).unwrap(),
            cpu.reg_read(RegisterARM64::ESR_EL3).unwrap()
        );

        assert_eq!(cpu.reg_read(RegisterARM64::SP_EL1).unwrap(), 0x1803_fd000);
        assert_eq!(cpu.reg_read(RegisterARM64::VBAR_EL3).unwrap(), 0x1801_ff000);
        let mut scr_el3 = RegisterARM64CP::new().op0(3).op1(6).crn(1).crm(1).op2(0);
        cpu.reg_read_arm64_coproc(&mut scr_el3).unwrap();
        assert_eq!(scr_el3.val, 0x430);
    }
}
