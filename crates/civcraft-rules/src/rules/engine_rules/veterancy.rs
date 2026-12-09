//! Veteran level data as the simulation consumes it.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VeteranLevel {
    pub name: String,
    pub base_raise_chance: i32,
    pub work_raise_chance: i32,
    pub power_factor: i32,
    pub move_bonus: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VeteranSystem {
    pub levels: Vec<VeteranLevel>,
}

impl VeteranSystem {
    pub fn level(&self, index: usize) -> Option<&VeteranLevel> {
        self.levels.get(index)
    }
}
