//! Orders checked by the campaign action predicates.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ActionId {
    BuildRoad,
    BuildIrrigation,
    BuildMine,
    BuildBase,
    Pillage,
    TransportBoard,
    TransportDeboard,
    TransportEmbark,
    TransportUnload,
    Clean,
    Fortify,
    Cultivate,
    Plant,
}

impl ActionId {
    pub const ALL: &[Self] = &[
        Self::BuildRoad,
        Self::BuildIrrigation,
        Self::BuildMine,
        Self::BuildBase,
        Self::Pillage,
        Self::TransportBoard,
        Self::TransportDeboard,
        Self::TransportEmbark,
        Self::TransportUnload,
        Self::Clean,
        Self::Fortify,
        Self::Cultivate,
        Self::Plant,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::BuildRoad => "Build Road",
            Self::BuildIrrigation => "Build Irrigation",
            Self::BuildMine => "Build Mine",
            Self::BuildBase => "Build Base",
            Self::Pillage => "Pillage",
            Self::TransportBoard => "Transport Board",
            Self::TransportDeboard => "Transport Deboard",
            Self::TransportEmbark => "Transport Embark",
            Self::TransportUnload => "Transport Unload",
            Self::Clean => "Clean",
            Self::Fortify => "Fortify",
            Self::Cultivate => "Cultivate",
            Self::Plant => "Plant",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|order| value.eq_ignore_ascii_case(order.name()))
    }
}

impl std::fmt::Display for ActionId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}
