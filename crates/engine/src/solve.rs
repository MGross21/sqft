mod field;
mod gaps;
mod judge;
mod outlook;
mod reach;
mod rules;
mod search;

use crate::item::Item;
use crate::layout::{Layout, Placement};
use crate::plan::Plan;
pub use gaps::Gap;
pub use judge::Judge;
pub use search::Solver;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Problem {
    pub plan: Plan,
    pub items: Vec<Item>,
    /// These stay exactly where they are.
    #[serde(default)]
    pub pinned: Vec<Placement>,
    #[serde(default)]
    pub wants: Wants,
}

/// What matters more than usual to the people who live here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Wants {
    /// Paths a wheelchair can use, to every door and piece.
    pub wide_paths: bool,
    pub open_floor: bool,
    /// The desk away from living areas, with no window glaring on its screen.
    pub quiet_desk: bool,
}

/// Scores one arrangement. For repeated scoring of the same problem keep a [`Judge`].
pub fn evaluate(problem: &Problem, placements: &[Placement]) -> Layout {
    Judge::of(problem).evaluate(placements)
}

/// The best layouts that also differ visibly from each other, best first.
pub fn pick_varied(problem: &Problem, mut layouts: Vec<Layout>, count: usize) -> Vec<Layout> {
    layouts.sort_by(|a, b| {
        a.left_out.len().cmp(&b.left_out.len()).then(b.score.total.total_cmp(&a.score.total))
    });
    let mut picked: Vec<Layout> = Vec::new();
    while picked.len() < count && !layouts.is_empty() {
        let value = |l: &Layout| {
            let near = picked.iter().map(|p| difference(problem, p, l)).fold(1.0, f32::min);
            let same = if near < 0.2 { 1e3 } else { 0.0 };
            l.score.total - 20.0 * l.left_out.len() as f32 + 25.0 * near.min(0.6) - same
        };
        let best = (0..layouts.len())
            .max_by(|&i, &j| value(&layouts[i]).total_cmp(&value(&layouts[j])).then(j.cmp(&i)))
            .unwrap_or(0);
        if !picked.is_empty()
            && value(&layouts[best])
                < picked[0].score.total * 0.55 - 20.0 * picked[0].left_out.len() as f32
        {
            break;
        }
        picked.push(layouts.swap_remove(best));
    }
    picked
}

/// 0 for the same arrangement, 1 for nothing in common; swapping identical pieces changes nothing.
pub fn difference(problem: &Problem, a: &Layout, b: &Layout) -> f32 {
    let (mut moved, mut total) = (0.0, 0.0);
    let mut used = vec![false; b.placements.len()];
    for p in &a.placements {
        let Some(item) = problem.items.iter().find(|i| i.id == p.item) else { continue };
        let weight = item.width * item.depth;
        if weight < 4_000.0 {
            continue;
        }
        total += weight;
        let twin = b
            .placements
            .iter()
            .enumerate()
            .filter(|(k, q)| {
                !used[*k]
                    && problem.items.iter().any(|i| {
                        i.id == q.item
                            && (i.kind, i.width, i.depth) == (item.kind, item.width, item.depth)
                    })
            })
            .map(|(k, q)| {
                let turned = if (p.turn, p.tilted) == (q.turn, q.tilted) { 0.0 } else { 0.5 };
                (k, (p.center.distance(q.center) / 150.0 + turned).min(1.0))
            })
            .min_by(|x, y| x.1.total_cmp(&y.1));
        match twin {
            Some((k, d)) => {
                used[k] = true;
                moved += weight * d;
            }
            None => moved += weight,
        }
    }
    if total > 0.0 { moved / total } else { 0.0 }
}
