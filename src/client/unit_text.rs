//! Wording and hotkeys for unit orders and movement, built from the typed
//! data the simulation's unit views return.

use crate::sim::{MovePoints, TransportAction, WorkKind};

/// The action-bar label for a road, irrigation or mine order.
pub(super) fn work_order_label(work: WorkKind) -> String {
    match work {
        WorkKind::Road => "Build road [R]".to_owned(),
        WorkKind::Railroad => "Build railroad [R]".to_owned(),
        WorkKind::Irrigation => "Irrigate [I]".to_owned(),
        WorkKind::Farmland => "Build farmland [I]".to_owned(),
        _ => format!("Build {} [M]", work.name()),
    }
}

pub(super) fn transport_label(action: TransportAction) -> &'static str {
    match action {
        TransportAction::Board => "Board [L]",
        TransportAction::Deboard => "Deboard [L]",
    }
}

pub(super) fn automate_label(explores: bool) -> &'static str {
    if explores {
        "Explore [A / X]"
    } else {
        "Automate [A / X]"
    }
}

/// Whole points, with the fraction a road leaves over: "2", "1 2/3".
pub(super) fn move_points(moves: MovePoints) -> String {
    let MovePoints {
        left, fragments, ..
    } = moves;
    let (whole, part) = (left.max(0) / fragments, left.max(0) % fragments);
    let (mut a, mut b) = (part, fragments);
    while b != 0 {
        (a, b) = (b, a % b);
    }
    match (whole, part) {
        (_, 0) => whole.to_string(),
        (0, _) => format!("{}/{}", part / a, fragments / a),
        _ => format!("{whole} {}/{}", part / a, fragments / a),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn move_points_show_the_fraction_left_by_roads() {
        for (left, shown) in [(12, "2"), (10, "1 2/3"), (3, "1/2"), (0, "0")] {
            let moves = MovePoints {
                left,
                fragments: 6,
                full: 2,
            };
            assert_eq!(move_points(moves), shown);
        }
    }

    #[test]
    fn work_orders_keep_their_hotkeys() {
        assert_eq!(work_order_label(WorkKind::Railroad), "Build railroad [R]");
        assert_eq!(work_order_label(WorkKind::Irrigation), "Irrigate [I]");
        assert_eq!(
            work_order_label(WorkKind::Mine),
            format!("Build {} [M]", WorkKind::Mine.name())
        );
    }
}
