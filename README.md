# Full tvOS Emulator

**An experimental open-source Apple TV hardware emulator written in Rust.**

The goal of this project is to emulate Apple TV hardware and execute the original tvOS boot process without requiring a physical Apple TV or a virtual machine.

We are working toward running original Apple firmware on a custom ARM64 hardware emulator.

> **Development status: Experimental.**
> The emulator currently executes real LLB bootloader code, but does not yet reach iBoot, XNU, or the tvOS interface.

---

## Project Goals

- Emulate Apple TV 4th Generation hardware (A8 / T7000).
- Implement ARM64 CPU execution and system registers.
- Recreate the hardware interfaces required by Apple's boot process.
- Execute the original LLB and iBoot bootloaders.
- Boot the original XNU kernel.
- Eventually run the original tvOS userspace.
- Reach the original tvOS Welcome Screen.

## Target Device

| Property | Value |
|---|---|
| Device | Apple TV HD (4th Generation) |
| Product identifier | AppleTV5,3 |
| Board | J42dAP |
| SoC | Apple A8 / T7000 |
| CPU architecture | ARM64 / ARMv8 |
| CPU cores | 2 |
| Tested firmware | tvOS 26.6 |
| Build | 23L773 |

**Important:** This project currently targets AppleTV5,3. Firmware for Apple TV 4K or other Apple TV models is not interchangeable.

---

## Current Development Status

| Component | Status |
|---|---|
| Firmware extraction and analysis | Done |
| DeviceTree extraction | Done |
| ARM64 Mach-O analysis | Implemented |
| LLB extraction | Done |
| Initial LLB execution | Working |
| First LLB ERET | Working |
| MMIO bus abstraction | Implemented |
| T7000 CPU frequency controller | Provisional |
| Continued LLB execution | In progress |
| iBoot handoff | Not reached |
| XNU kernel boot | Not started |
| tvOS userspace | Not started |
| Welcome Screen | Not started |

### Latest milestone

The emulator executes the original LLB bootloader and reaches its hardware initialization code.

The latest confirmed execution reaches an unresolved MMIO read:

- Address: `0x20E02A024`
- Program counter: `0x18038F038`

The corresponding hardware behavior is still under investigation.

---

# Getting Started

## Requirements

- macOS or Linux
- Rust toolchain and Cargo
- CMake
- Git
- Apple TV 5,3 firmware
- `ipsw` firmware analysis utility

### Install Rust

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

### Install dependencies on macOS

```bash
brew install cmake pkgconf
```

### Install ipsw

The project uses the `ipsw` utility from:

https://github.com/blacktop/ipsw

Follow its installation instructions for your operating system.

---

# Obtaining tvOS Firmware

The emulator does not distribute Apple firmware. You must obtain a compatible IPSW file yourself.

### Required firmware

The currently researched firmware is:

| Property | Required value |
|---|---|
| Device | Apple TV HD |
| Identifier | AppleTV5,3 |
| Version | 26.6 |
| Build | 23L773 |
| Filename | `AppleTV5,3_26.6_23L773_Restore.ipsw` |

### Where to get it

You can check firmware availability and download links here:

- [IPSW Downloads — Apple TV HD (AppleTV5,3)](https://ipsw.me/device/AppleTV5,3)
- [Apple Support — Apple software updates](https://support.apple.com/)

IPSW.me provides firmware listings and download links. Firmware files are hosted separately, commonly on Apple's servers.

**Important:** Firmware availability may change. Make sure the downloaded file matches the device identifier and build listed above. A similarly named firmware for another Apple TV model will not work.

---

# Extracting the Firmware

The following instructions are for macOS.

### 1. Create a working directory

```bash
mkdir -p ~/Documents/tvOS
cd ~/Documents/tvOS
```

### 2. Place the IPSW file in the directory

Expected file:

```text
AppleTV5,3_26.6_23L773_Restore.ipsw
```

### 3. Unpack the IPSW archive

An IPSW is a ZIP-based archive.

```bash
mkdir -p tvOS-26.6
ditto -x -k AppleTV5,3_26.6_23L773_Restore.ipsw tvOS-26.6
```

The extracted directory should contain firmware components and a `BuildManifest.plist`.

### 4. Extract the LLB and iBoot payloads

Navigate into the extracted firmware:

```bash
cd ~/Documents/tvOS/tvOS-26.6
```

Use `ipsw` to extract the relevant IMG4 payloads:

```bash
ipsw img4 im4p extract Firmware/all_flash/iBoot.j42d.RELEASE.im4p
ipsw img4 im4p extract Firmware/all_flash/LLB.j42d.RELEASE.im4p
```

Expected output files:

```text
Firmware/all_flash/
├── iBoot.j42d.RELEASE.payload
└── LLB.j42d.RELEASE.payload
```

These are raw bootloader payloads, not ordinary Mach-O executables.

### 5. Decompress the kernelcache

Locate the kernelcache IM4P in the extracted firmware. The exact filename can depend on the firmware build.

For the researched firmware, the decompressed kernel is:

```text
kernelcache.release.j42d.decompressed
```

The `ipsw` utility provides kernel decompression functionality:

```bash
ipsw kernel dec --help
```

Use the syntax shown by your installed `ipsw` version to decompress the matching kernelcache component.

### 6. DeviceTree

The DeviceTree is required for hardware analysis.

Locate the matching J42dAP DeviceTree component in the firmware, extract its IMG4 payload, and convert it to JSON using the `ipsw dtree` commands:

```bash
ipsw dtree --help
```

The researched project uses:

```text
analysis/device-tree.json
```

**Note:** Extraction commands and component paths may differ between firmware builds. Always verify that the component belongs to AppleTV5,3 / J42dAP.

---

# Project Structure

```text
full-tvos-emulator/
│
├── src/
│   ├── cpu/
│   │   ├── backend.rs
│   │   ├── state.rs
│   │   └── error.rs
│   │
│   ├── firmware/
│   │   └── macho.rs
│   │
│   ├── devices/
│   │
│   ├── memory.rs
│   ├── machine.rs
│   ├── boot.rs
│   └── main.rs
│
├── DEVELOPMENT_STATUS.md
├── Cargo.toml
└── README.md
```

The structure may evolve as additional hardware components are implemented.

---

# Building the Emulator

Clone the repository:

```bash
git clone https://github.com/YOUR_USERNAME/full-tvos-emulator.git
cd full-tvos-emulator
```

Build:

```bash
cargo build
```

Run tests:

```bash
cargo test
```

Run the emulator:

```bash
cargo run
```

The emulator is experimental. Stopping at an unresolved hardware dependency is expected during current development.

---

# Technology Stack

- **Rust** — primary implementation language.
- **Unicorn Engine** — ARM64 instruction execution.
- **Capstone** — firmware disassembly.
- **Mach-O** — Apple executable format.
- **DeviceTree** — hardware description analysis.
- **IMG4 / IPSW** — Apple firmware formats.

---

# Roadmap

- [x] Obtain and analyze Apple TV firmware
- [x] Extract LLB and iBoot payloads
- [x] Analyze DeviceTree
- [x] Implement ARM64 firmware parsing
- [x] Execute initial LLB code
- [x] Reach the first LLB exception return
- [x] Implement an initial MMIO bus
- [ ] Resolve remaining LLB hardware dependencies
- [ ] Reach iBoot handoff
- [ ] Execute original iBoot
- [ ] Implement hardware required by XNU
- [ ] Boot XNU
- [ ] Start tvOS userspace
- [ ] Display the original tvOS Welcome Screen

---

# Contributing

Contributions are welcome!

You can help with:

- ARM64 CPU emulation
- Apple A8 / T7000 hardware research
- MMIO device implementation
- DeviceTree analysis
- LLB and iBoot reverse engineering
- XNU boot research
- Rust development
- Documentation and testing

You do not need to be an expert in every area to contribute.

Please open an issue before making major architectural changes.

---

# Legal Disclaimer

This is an independent research and emulation project.

It is not affiliated with, endorsed by, or associated with Apple Inc.

Apple, Apple TV, tvOS, and related trademarks belong to Apple Inc.

This repository does not distribute Apple's proprietary firmware, operating system binaries, or copyrighted resources. Users must obtain their own firmware and are responsible for complying with applicable laws and licensing terms.

---

**Built with Rust, curiosity, and reverse engineering.**

Contributions, research, and ideas are welcome!
