//! Passive samples. Never read world state outside the seat or persist diagnostics.
use super::{Actor, Memory, PlanKind, Production, Role, SeatView};
use civcraft_sim::agent_api::{Resource, Tech, UnitKind};

pub(crate) fn reservations(memory: &Memory) -> [usize; 3] {
    let reserve = memory
        .assignments
        .iter()
        .filter(|a| a.role == Role::Reserve)
        .count();
    let committed = memory
        .plans
        .iter()
        .filter(|p| p.kind == PlanKind::Campaign)
        .map(|p| p.units.len())
        .sum();
    [reserve, committed, memory.home_guard.len()]
}

pub(crate) fn report(actor: &mut Actor<'_, '_>, memory: &Memory, before: [usize; 3]) {
    let after = reservations(memory);
    let sample = actor.view().turn() % 10 == 1;
    if sample || before != after || memory.campaigns.demand.is_some() {
        let [r, c, h] = before;
        let [rs, cs, hs] = after;
        actor.turn.trace(
            "force_balance",
            &format!(
                "reserve={r}/{rs} committed={c}/{cs} guard={h}/{hs} posture={:?}",
                memory.posture
            ),
        );
    }
    if sample {
        let detail = capabilities(&actor.view());
        actor.turn.trace("strategic_capacity", &detail);
    }
}

fn capabilities(view: &SeatView<'_>) -> String {
    let mut sources = [[0usize; 3]; 3];
    let size = view.map_size();
    for y in 0..size.height {
        for x in 0..size.width {
            let Some(tile) = view.tile(x, y) else {
                continue;
            };
            let i = match tile.resource {
                Some(Resource::Horses) => 0,
                Some(Resource::Iron) => 1,
                Some(Resource::Saltpeter) => 2,
                _ => continue,
            };
            sources[i][0] += 1;
            if tile.owner == Some(view.seat()) {
                sources[i][1] += 1;
                sources[i][2] += usize::from(tile.road || tile.railroad);
            }
        }
    }
    let source = |[known, own, road]: [usize; 3]| format!("{known}/{own}/{road}");
    let cities = view.cities();
    let legal = |name: &str, kind| {
        let known = Tech::from_name(name).is_some_and(|tech| view.knows_advance(tech));
        let able = cities
            .iter()
            .filter(|city| city.build_choices.contains(&Production::Unit(kind)))
            .count();
        format!("{}/{able}", u8::from(known))
    };
    let [science, tax, luxury] = view.rates();
    let budget = |rates| {
        view.budget_at_rates(rates).map_or_else(
            || "na".to_owned(),
            |b| format!("{}/{}/{}", b.science, b.net_gold(), b.unit_upkeep),
        )
    };
    format!(
        "cities={} horses={} iron={} saltpeter={} knight={} cavalry={} access={}/{}/{} rates={science}/{tax}/{luxury} budget={} science_plus10={}",
        cities.len(),
        source(sources[0]),
        source(sources[1]),
        source(sources[2]),
        legal("Chivalry", UnitKind::Knight),
        legal("Military Tradition", UnitKind::Cavalry),
        u8::from(view.has_resource(Resource::Horses)),
        u8::from(view.has_resource(Resource::Iron)),
        u8::from(view.has_resource(Resource::Saltpeter)),
        budget(view.rates()),
        budget([science + 10, tax - 10, luxury])
    )
}
