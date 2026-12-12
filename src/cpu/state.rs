#[derive(Debug, Clone)]
pub struct CpuState {
    pub x: [u64; 31],
    pub sp: u64,
    pub pc: u64,
    pub cpsr: u64,
}

impl CpuState {
    pub fn new() -> Self {
        Self {
            x: [0; 31],
            sp: 0,
            pc: 0,
            cpsr: 0,
        }
    }

    pub fn reset(&mut self, entry_point: u64) {
        self.x = [0; 31];
        self.sp = 0;
        self.pc = entry_point;
        self.cpsr = 0;
    }
}
