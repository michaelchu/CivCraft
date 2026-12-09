//! Read-only provider registry, independent from analyzer registration.
use crate::sim::{Simulation, observation::Snapshot, trace::Phase};
use std::collections::BTreeSet;

pub trait SnapshotProvider {
    fn id(&self) -> &'static str;
    fn capture(&self, simulation: &Simulation, snapshot: &mut Snapshot);
}
/// Declares one provider per `id => observe_method` pair. Each provider
/// inserts `game.observe_method()` into the snapshot under its id.
macro_rules! providers {
    ($($(#[$cfg:meta])* $name:ident, $id:literal => $observe:ident;)*) => {
        $(
            $(#[$cfg])*
            struct $name;
            $(#[$cfg])*
            impl SnapshotProvider for $name {
                fn id(&self) -> &'static str {
                    $id
                }
                fn capture(&self, game: &Simulation, snapshot: &mut Snapshot) {
                    snapshot.insert(self.id(), game.$observe());
                }
            }
        )*
        /// Every provider id, in the order they are listed here.
        pub const IDS: &[&str] = &[$($(#[$cfg])* $id),*];
        fn provider(id: &str) -> Option<Box<dyn SnapshotProvider>> {
            match id {
                $($(#[$cfg])* $id => Some(Box::new($name)),)*
                _ => None,
            }
        }
    };
}
providers! {
    Cities, "cities" => observe_cities;
    Civilizations, "civilizations" => observe_civilizations;
    Territory, "territory" => observe_territory;
    Units, "units" => observe_units;
    Lifecycle, "lifecycle" => observe_lifecycle;
    Research, "research" => observe_research;
    Governments, "governments" => observe_governments;
    Diplomacy, "diplomacy" => observe_diplomacy;
    Religion, "religion" => observe_religion;
    #[cfg(feature = "minimap-png")]
    Minimap, "minimap" => observe_minimap;
}
pub fn build(ids: &BTreeSet<String>) -> Result<Vec<Box<dyn SnapshotProvider>>, String> {
    ids.iter()
        .map(|id| provider(id).ok_or_else(|| format!("unknown snapshot provider {id}")))
        .collect()
}
pub fn capture(
    game: &Simulation,
    providers: &[Box<dyn SnapshotProvider>],
    phase: Phase,
) -> Snapshot {
    let mut snapshot = Snapshot::new(game.turn(), phase, game.cities().len());
    for provider in providers {
        provider.capture(game, &mut snapshot);
    }
    snapshot
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Serialize;
    #[derive(Serialize, PartialEq, Debug)]
    struct Custom {
        count: u32,
    }
    #[test]
    fn arbitrary_typed_domains_need_no_snapshot_schema_edit() {
        let mut snapshot = Snapshot::new(1, Phase::Initial, 0);
        snapshot.insert("custom", Custom { count: 7 });
        assert_eq!(snapshot.get::<Custom>("custom"), Some(&Custom { count: 7 }));
        assert_eq!(
            serde_json::to_value(&snapshot).unwrap()["custom"]["count"],
            7
        );
        assert!(snapshot.get::<u32>("custom").is_none());
    }
}
