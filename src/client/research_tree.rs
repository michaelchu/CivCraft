//! Technology graph layout and connection routing for the research screen.

use crate::rules::{Tech, TechEra};
use macroquad::prelude::*;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

pub(crate) const NODE_SIZE: Vec2 = vec2(190.0, 52.0);
/// Stretches Civ III science-screen coordinates so cards never overlap.
const POSITION_SCALE: Vec2 = vec2(1.8, 1.15);
const ERA_GAP: f32 = 285.0;
/// Civ III positions this close vertically are drawn on one level.
const ROW_SNAP: f32 = 12.0;
/// Clearance between a connection and a card it passes.
const CLEARANCE: f32 = 9.0;

pub(crate) const RESEARCH_AGES: [(&str, TechEra); 4] = [
    ("Ancient Times", TechEra::Ancient),
    ("Middle Ages", TechEra::MiddleAges),
    ("Industrial Age", TechEra::Industrial),
    ("Modern Times", TechEra::Modern),
];

pub(crate) struct TreeEdge {
    pub(crate) from: Tech,
    pub(crate) to: Tech,
    pub(crate) points: Vec<Vec2>,
}

pub(crate) struct ResearchTree {
    pub(crate) nodes: Vec<(Tech, Vec2)>,
    pub(crate) edges: Vec<TreeEdge>,
    pub(crate) size: Vec2,
}

impl ResearchTree {
    pub(crate) fn new() -> Self {
        let advances: Vec<_> = Tech::all()
            .filter(|tech| tech.is_researchable_advance())
            .collect();
        let mut links = Vec::new();
        for &tech in &advances {
            links.extend(tech.prerequisites().iter().map(|&req| (req, tech)));
        }
        // Future Tech requires the whole catalog. Connecting the terminal
        // advances expresses that requirement without duplicating their links.
        for &tech in &advances {
            if !links.iter().any(|&(from, _)| from == tech) {
                links.push((tech, Tech::FUTURE));
            }
        }

        // Each era keeps the arrangement of its Civ III science screen, placed
        // side by side. Future Tech follows the last one.
        let mut nodes = Vec::with_capacity(advances.len() + 1);
        let mut era_left = 0.0;
        for era in TechEra::ALL {
            let mut placed: Vec<_> = advances
                .iter()
                .filter(|tech| tech.era() == era)
                .map(|&tech| (tech, catalog_position(tech) * POSITION_SCALE))
                .collect();
            level_rows(&mut placed);
            let min = placed
                .iter()
                .fold(Vec2::INFINITY, |min, &(_, at)| min.min(at));
            let mut right = era_left;
            for (tech, at) in placed {
                let center = at - min + NODE_SIZE * 0.5 + vec2(era_left, 0.0);
                right = f32::max(right, center.x + NODE_SIZE.x * 0.5);
                nodes.push((tech, center));
            }
            era_left = right + ERA_GAP;
        }
        let height = nodes
            .iter()
            .fold(0.0, |height, &(_, c)| f32::max(height, c.y))
            + NODE_SIZE.y * 0.5;
        let future_x = era_left - ERA_GAP + NODE_SIZE.x;
        nodes.push((Tech::FUTURE, vec2(future_x, height * 0.5)));
        let size = vec2(future_x + NODE_SIZE.x * 0.5, height);

        let center = |tech| nodes.iter().find(|(node, _)| *node == tech).unwrap().1;
        let mut routers: Vec<_> = TechEra::ALL
            .into_iter()
            .map(|era| {
                let cards = nodes
                    .iter()
                    .filter(|(tech, _)| tech.era() == era)
                    .map(|&(_, c)| c)
                    .collect();
                Router::new(cards)
            })
            .collect();
        let edges = links
            .into_iter()
            .map(|(from, to)| {
                // Links between eras are never drawn: each tab shows one era.
                let points = if from.era() == to.era() {
                    routers[to.era().index()].route(from, to, center(from), center(to))
                } else {
                    vec![center(from), center(to)]
                };
                TreeEdge { from, to, points }
            })
            .collect();
        Self { nodes, edges, size }
    }

    pub(crate) fn center(&self, tech: Tech) -> Vec2 {
        self.nodes.iter().find(|(node, _)| *node == tech).unwrap().1
    }

    pub(crate) fn age(&self, tech: Tech) -> usize {
        tech.era().index()
    }

    pub(crate) fn bounds(&self, age: usize) -> Rect {
        let era = TechEra::ALL[age.min(TechEra::ALL.len() - 1)];
        let (left, right) = self
            .nodes
            .iter()
            .filter(|(tech, _)| tech.era() == era)
            .map(|(_, center)| (center.x - NODE_SIZE.x * 0.5, center.x + NODE_SIZE.x * 0.5))
            .fold(
                (f32::INFINITY, f32::NEG_INFINITY),
                |(left, right), bounds| (left.min(bounds.0), right.max(bounds.1)),
            );
        Rect::new(left, 0.0, right - left, self.size.y)
    }

    pub(crate) fn ancestors(&self, goal: Tech) -> Vec<Tech> {
        if goal == Tech::UNSET {
            return Vec::new();
        }
        let mut found = vec![goal];
        let mut cursor = 0;
        while cursor < found.len() {
            let node = found[cursor];
            for era in TechEra::ALL.into_iter().filter(|era| *era < node.era()) {
                for required in
                    Tech::all().filter(|tech| tech.era() == era && tech.is_required_for_era())
                {
                    if !found.contains(&required) {
                        found.push(required);
                    }
                }
            }
            for edge in self.edges.iter().filter(|edge| edge.to == node) {
                if !found.contains(&edge.from) {
                    found.push(edge.from);
                }
            }
            cursor += 1;
        }
        found
    }
}

fn level_rows(placed: &mut [(Tech, Vec2)]) {
    let mut order: Vec<_> = (0..placed.len()).collect();
    order.sort_by(|&a, &b| placed[a].1.y.total_cmp(&placed[b].1.y));
    let mut row = f32::NEG_INFINITY;
    for i in order {
        if placed[i].1.y - row > ROW_SNAP {
            row = placed[i].1.y;
        }
        placed[i].1.y = row;
    }
}

fn catalog_position(tech: Tech) -> Vec2 {
    let [x, y] = crate::rules::technologies::catalog()
        .technologies
        .iter()
        .find(|definition| definition.runtime_index == tech.0)
        .and_then(|definition| definition.position)
        .unwrap_or_else(|| panic!("{} has no research screen position", tech.name()));
    vec2(x as f32, y as f32)
}

/// Orthogonal connection routing on the grid of lines that run beside cards.
struct Router {
    xs: Vec<f32>,
    ys: Vec<f32>,
    cards: Vec<Rect>,
    /// The link last drawn along each grid segment, keyed by its two points.
    used: HashMap<(usize, usize), (Tech, Tech)>,
}

impl Router {
    fn new(centers: Vec<Vec2>) -> Self {
        let cards: Vec<_> = centers
            .iter()
            .map(|&c| {
                let corner = c - NODE_SIZE * 0.5;
                Rect::new(corner.x, corner.y, NODE_SIZE.x, NODE_SIZE.y)
            })
            .collect();
        let mut xs = Vec::new();
        let mut ys = Vec::new();
        for card in &cards {
            for step in [1.0, 2.0] {
                let margin = CLEARANCE * step;
                xs.extend([card.x - margin, card.right() + margin]);
                ys.extend([card.y - margin, card.bottom() + margin]);
            }
            xs.extend([card.x, card.right()]);
            ys.push(card.y + card.h * 0.5);
        }
        for lines in [&mut xs, &mut ys] {
            lines.sort_by(f32::total_cmp);
            lines.dedup_by(|a, b| (*a - *b).abs() < 0.5);
        }
        Self {
            xs,
            ys,
            cards,
            used: HashMap::new(),
        }
    }

    /// Cheapest path from the right edge of one card to the left edge of
    /// another. Turns cost extra, as does running along an unrelated link;
    /// links sharing an end may share a trunk.
    fn route(&mut self, from: Tech, to: Tech, start: Vec2, end: Vec2) -> Vec<Vec2> {
        const TURN: u32 = 60;
        const SHARED_PENALTY: u32 = 6;
        let columns = self.xs.len();
        let nearest = |lines: &[f32], value: f32| {
            (0..lines.len())
                .min_by(|&a, &b| {
                    (lines[a] - value)
                        .abs()
                        .total_cmp(&(lines[b] - value).abs())
                })
                .unwrap()
        };
        let index = |p: Vec2| nearest(&self.ys, p.y) * columns + nearest(&self.xs, p.x);
        let half = vec2(NODE_SIZE.x * 0.5, 0.0);
        let source = index(start + half);
        let target = index(end - half);
        let point = |i: usize| vec2(self.xs[i % columns], self.ys[i / columns]);

        // A state is a grid point plus whether it was entered horizontally.
        let first = source * 2;
        let mut cost = vec![u32::MAX; columns * self.ys.len() * 2];
        let mut previous = vec![usize::MAX; cost.len()];
        let mut queue = BinaryHeap::from([Reverse((0, first))]);
        cost[first] = 0;
        let mut found = None;
        while let Some(Reverse((spent, state))) = queue.pop() {
            let (here, horizontal) = (state / 2, state % 2 == 0);
            if here == target && horizontal {
                found = Some(state);
                break;
            }
            if spent > cost[state] {
                continue;
            }
            let (column, row) = (here % columns, here / columns);
            let neighbors = [
                (column > 0).then(|| (here - 1, true)),
                (column + 1 < columns).then(|| (here + 1, true)),
                (row > 0).then(|| (here - columns, false)),
                (row + 1 < self.ys.len()).then(|| (here + columns, false)),
            ];
            for (next, sideways) in neighbors.into_iter().flatten() {
                let (a, b) = (point(here), point(next));
                let middle = (a + b) * 0.5;
                // Leave the source and enter the target rightwards.
                if (here == source && next != here + 1)
                    || (next == target && here + 1 != target)
                    || self.cards.iter().any(|card| {
                        middle.x > card.x
                            && middle.x < card.right()
                            && middle.y > card.y
                            && middle.y < card.bottom()
                    })
                {
                    continue;
                }
                let mut step = a.distance(b).round() as u32;
                if self
                    .used
                    .get(&(here.min(next), here.max(next)))
                    .is_some_and(|&(f, t)| f != from && t != to)
                {
                    step *= SHARED_PENALTY;
                }
                if horizontal != sideways {
                    step += TURN;
                }
                let state_next = next * 2 + usize::from(!sideways);
                if spent + step < cost[state_next] {
                    cost[state_next] = spent + step;
                    previous[state_next] = state;
                    queue.push(Reverse((spent + step, state_next)));
                }
            }
        }

        let mut state = found.unwrap_or_else(|| panic!("no route from {from:?} to {to:?}"));
        let mut path = vec![state / 2];
        while previous[state] != usize::MAX {
            state = previous[state];
            path.push(state / 2);
        }
        path.reverse();
        for pair in path.windows(2) {
            let key = (pair[0].min(pair[1]), pair[0].max(pair[1]));
            self.used.insert(key, (from, to));
        }
        let mut points: Vec<Vec2> = Vec::new();
        for next in path.into_iter().map(point) {
            if let [.., a, b] = points[..]
                && ((a.x == b.x && b.x == next.x) || (a.y == b.y && b.y == next.y))
            {
                points.pop();
            }
            points.push(next);
        }
        points
    }
}

pub(super) fn shared_tree() -> &'static ResearchTree {
    static TREE: std::sync::OnceLock<ResearchTree> = std::sync::OnceLock::new();
    TREE.get_or_init(ResearchTree::new)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(center: Vec2) -> Rect {
        let corner = center - NODE_SIZE * 0.5;
        Rect::new(corner.x, corner.y, NODE_SIZE.x, NODE_SIZE.y)
    }

    #[test]
    fn cards_never_overlap() {
        let tree = ResearchTree::new();
        for (i, &(a, at)) in tree.nodes.iter().enumerate() {
            for &(b, other) in &tree.nodes[i + 1..] {
                assert!(!card(at).overlaps(&card(other)), "{a:?} overlaps {b:?}");
            }
        }
    }

    #[test]
    fn links_within_an_era_are_orthogonal_and_avoid_cards() {
        let tree = ResearchTree::new();
        for edge in tree.edges.iter().filter(|e| e.from.era() == e.to.era()) {
            for pair in edge.points.windows(2) {
                let (min, max) = (pair[0].min(pair[1]), pair[0].max(pair[1]));
                assert!(min.x == max.x || min.y == max.y);
                for &(tech, center) in tree.nodes.iter().filter(|n| n.0.era() == edge.to.era()) {
                    let rect = card(center);
                    assert!(
                        max.x <= rect.x + 0.5
                            || min.x >= rect.right() - 0.5
                            || max.y <= rect.y + 0.5
                            || min.y >= rect.bottom() - 0.5,
                        "{:?} to {:?} crosses {tech:?}",
                        edge.from,
                        edge.to
                    );
                }
            }
        }
    }
}
