# Development Status

## Current milestone

The real LLB executes its first EL3-to-EL1 transition, initializes one T7000
cluster performance-controller entry, and then faults on a separate unmapped
read. Neither iBoot nor XNU has been reached.

## Completed and verified

- Loaded `LLB.j42d.RELEASE.payload` at `0x180380000`; execution starts at
  `0x180380154`.
- Verified the first ERET target at `0x180396A48` and subsequent execution in
  EL0t.
- Added a reusable MMIO bus with non-overlapping device registration, address
  routing, width/range validation, and explicit errors for unsupported or
  uninitialized accesses.
- Registered the T7000 cluster performance controller at `0x202220000`, size
  `0x1000`, matching the T7000 DeviceTree compatible and `reg` entry.
- Added a provisional PSINFO1 byte-table model. It only returns bytes
  initialized by LLB writes; it does not guess reset values or emulate DVFS
  transitions.
- Added tests for MMIO routing, overlap rejection, PSINFO1 write/read behavior,
  uninitialized reads, and unsupported register/width accesses.

## Latest execution evidence

- Guest instruction at `0x18038F02C` is `STR X8, [X22]`. At that point,
  `X22=0x202220068` and `X8=0x80000`.
- Unicorn's MMIO callbacks surfaced that guest 64-bit store as two 32-bit
  callbacks: `0x80000` at `0x202220068`, followed by `0` at `0x20222006C`.
  This is callback evidence, not proof of the physical bus transaction width.
- LLB then reaches `0x18038F038`, `LDR W8, [X8]`, with
  `X8=0x20E02A024`. The read is unmapped and Unicorn exits with
  `READ_UNMAPPED`.
- At the stop: `PSTATE=0x800000C0` (EL0t), `X22=0x202220068`, and
  `X23=0x016E3600` (24 MHz).
- Latest verified execution address before the fault: `0x18038F034`, the
  helper return immediately before the unmapped read.
- iBoot, DeviceTree handoff, and XNU have not been reached.

## Hardware evidence and confidence

- The [Barebox T7000 DeviceTree](https://github.com/frantony/barebox/blob/master/dts/src/arm64/apple/t7000.dtsi)
  identifies `0x202220000` as `apple,t7000-cluster-cpufreq`, compatible with
  `apple,s5l8960x-cluster-cpufreq`, and maps `0x1000` bytes.
- The [Linux Apple SoC cpufreq driver](https://github.com/koenkooi/linux/blob/master/drivers/cpufreq/apple-soc-cpufreq.c)
  documents command/status registers at offsets `0x20` and `0x50` for the
  S5L8960X-compatible layout. LLB has not yet accessed those registers.
- The PSINFO1 table interpretation is provisional: actual LLB writes at
  `0x202220068`, while the remaining table layout is informed by related A9
  research and has not been independently confirmed for T7000.
- The next read, `0x20E02A024`, is not explained by available T7000 evidence.
  The published T7000 DeviceTree PMGR range ends at `0x20E024000`; the address
  is outside it. A related S8000 emulator maps a broader PMGR window but treats
  most unknown registers generically, which is not sufficient evidence to
  reproduce a T7000 value or behavior.

## Known limitations

- Only the observed PSINFO1 data window is modeled; CPU frequency changes,
  command/status registers, and other controller behavior remain unsupported.
- The MMIO bus currently registers only the evidence-backed T7000 cluster
  performance-controller window.
- The access at `0x20E02A024` remains unresolved; no guessed value has been
  supplied.
- Full guest RAM layout, MMU/address translation, timers, interrupts, UART,
  storage, display, and Apple-specific peripherals are not implemented.
- iBoot, DeviceTree, kernelcache, and boot arguments are not loaded by the
  runner.

## Next concrete tasks

1. Trace the code using `0x20E02A024` and identify its owning T7000 block and
   register semantics from firmware evidence or a matching implementation.
2. Add only supported behavior to the MMIO bus, rerun LLB, and record each new
   access/fault without defaulting unknown reads to zero.
3. Continue until an evidenced LLB handoff to iBoot is reached; then load and
   execute the actual iBoot payload.
4. Build the minimum real boot environment for iBoot and XNU only after their
   memory and device requirements are observed.

## Latest tests

- `cargo test`: 6 tests passed.
- `cargo run` from the emulator project directory: actual LLB MMIO writes at
  `0x202220068` and `0x20222006C` were handled; execution then stopped at the
  unmapped read `0x20E02A024` and exited nonzero. No later boot milestone is
  claimed.
