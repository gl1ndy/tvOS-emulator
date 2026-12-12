use super::error::CpuError;
use super::state::CpuState;

pub trait CpuBackend {
    fn reset(&mut self, entry_point: u64);

    fn execute(&mut self, cycles: u64) -> Result<(), CpuError>;

    fn state(&self) -> &CpuState;

    fn state_mut(&mut self) -> &mut CpuState;
}
