//! Decode each supported layout as a complete payload. Missing extensions
//! default only when the header predates them, never on a short read.
use super::{
    MAX_PAYLOAD, TurnState, codec, invalid,
    schema::{SavedCampaign, SavedCampaignV62, SavedCampaignV63, SavedCampaignV64},
};
use crate::sim::{CityId, UnitId, diplomacy, terrain_work::ForestHistory};
use bincode::Options;
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
};

// 0x4A stores the source of an ongoing disease outbreak in the old flag slot.
// 0x4B adds exhausted regions, 0x4C adds turn state and 0x4D adds schedules.
pub(super) const TURN_STATE_HEADER: &[u8] = b"CIVCRAFT\0\x4C";
pub(super) const HEADER: &[u8] = b"CIVCRAFT\0\x4E";

type Exhausted = (BTreeSet<(usize, usize)>, BTreeMap<(usize, usize), u8>);

/// Fields appended after the 0x41 core. This is a decoding destination only.
#[derive(Default)]
pub(super) struct Extensions<Schedules> {
    pub forests: ForestHistory,
    pub nuclear_events: i32,
    pub airfields_used: BTreeSet<(i32, i32)>,
    pub trespasses: BTreeMap<(usize, usize), diplomacy::Trespass>,
    pub land_targets: BTreeSet<(usize, CityId)>,
    pub records: diplomacy::record::Records,
    pub dealings: diplomacy::demands::Dealings,
    pub second_roles: (BTreeSet<CityId>, BTreeSet<UnitId>),
    pub raiders: BTreeSet<UnitId>,
    pub exhausted: Exhausted,
    pub turn_state: TurnState,
    pub schedules: Schedules,
}

type Decoder<Schedules> = fn(&[u8]) -> bincode::Result<(SavedCampaign<'_>, Extensions<Schedules>)>;

/// Select the exact tuple shape before reading the potentially large payload.
/// The caller supplies the 0x4D schedule type from the campaign fields.
/// This keeps layout selection independent of the turn orchestrator.
pub(super) fn decoder<Schedules: serde::de::DeserializeOwned + Default>(
    header: &[u8],
) -> io::Result<Decoder<Schedules>> {
    macro_rules! layout {
        ($($field:ident),+) => {
            |bytes| {
                let mut extra = Extensions::default();
                let saved;
                (saved, $(extra.$field),+) = codec(MAX_PAYLOAD).deserialize(bytes)?;
                Ok((saved, extra))
            }
        };
    }
    macro_rules! core {
        ($schema:ty) => {
            |bytes| {
                let saved: $schema = codec(MAX_PAYLOAD).deserialize(bytes)?;
                Ok((saved.into(), Extensions::default()))
            }
        };
    }
    Ok(match header {
        b"CIVCRAFT\0\x3E" => core!(SavedCampaignV62<'_>),
        b"CIVCRAFT\0\x3F" => core!(SavedCampaignV63<'_>),
        b"CIVCRAFT\0\x40" => core!(SavedCampaignV64<'_>),
        b"CIVCRAFT\0\x41" => |bytes| {
            Ok((
                codec(MAX_PAYLOAD).deserialize(bytes)?,
                Extensions::default(),
            ))
        },
        b"CIVCRAFT\0\x42" => layout!(forests),
        b"CIVCRAFT\0\x43" => layout!(forests, nuclear_events),
        b"CIVCRAFT\0\x44" => layout!(forests, nuclear_events, airfields_used),
        b"CIVCRAFT\0\x45" => layout!(forests, nuclear_events, airfields_used, trespasses),
        b"CIVCRAFT\0\x46" => layout!(
            forests,
            nuclear_events,
            airfields_used,
            trespasses,
            land_targets
        ),
        b"CIVCRAFT\0\x47" => layout!(
            forests,
            nuclear_events,
            airfields_used,
            trespasses,
            land_targets,
            records,
            dealings
        ),
        b"CIVCRAFT\0\x48" => layout!(
            forests,
            nuclear_events,
            airfields_used,
            trespasses,
            land_targets,
            records,
            dealings,
            second_roles
        ),
        b"CIVCRAFT\0\x49" | b"CIVCRAFT\0\x4A" => layout!(
            forests,
            nuclear_events,
            airfields_used,
            trespasses,
            land_targets,
            records,
            dealings,
            second_roles,
            raiders
        ),
        b"CIVCRAFT\0\x4B" => layout!(
            forests,
            nuclear_events,
            airfields_used,
            trespasses,
            land_targets,
            records,
            dealings,
            second_roles,
            raiders,
            exhausted
        ),
        TURN_STATE_HEADER => layout!(
            forests,
            nuclear_events,
            airfields_used,
            trespasses,
            land_targets,
            records,
            dealings,
            second_roles,
            raiders,
            exhausted,
            turn_state
        ),
        b"CIVCRAFT\0\x4D" | HEADER => layout!(
            forests,
            nuclear_events,
            airfields_used,
            trespasses,
            land_targets,
            records,
            dealings,
            second_roles,
            raiders,
            exhausted,
            turn_state,
            schedules
        ),
        _ => return Err(invalid("Unsupported CivCraft save format")),
    })
}
