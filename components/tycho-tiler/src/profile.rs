use serde::{Deserialize, Serialize};

use crate::grid::Rect;

/// Declarative startup placement rule matched by `app_id` and optional title substring.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct StartupRule {
    pub app_id: String,
    pub title_substring: Option<String>,
    pub rect: Rect,
    pub workspace: u32,
    pub command: Option<String>,
}

/// Resolved startup target geometry and workspace index for a newly mapped window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct StartupPlacement {
    pub rect: Rect,
    pub workspace: u32,
}

/// Resolves the `nth_window_of_app`-th (0-based) matching [`StartupRule`] in slice order.
///
/// Matches exact `app_id` and, when `rule.title_substring` is `Some(sub)`, requires
/// `title.is_some_and(|t| t.contains(sub))`.
pub fn resolve_startup(
    rules: &[StartupRule],
    app_id: &str,
    title: Option<&str>,
    nth_window_of_app: usize,
) -> Option<StartupPlacement> {
    rules
        .iter()
        .filter(|rule| {
            rule.app_id == app_id
                && match rule.title_substring.as_deref() {
                    None => true,
                    Some(sub) => title.is_some_and(|t| t.contains(sub)),
                }
        })
        .nth(nth_window_of_app)
        .map(|rule| StartupPlacement {
            rect: rule.rect,
            workspace: rule.workspace,
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grid::{AspectProfile, Direction, Edge, TileId};
    use crate::slippery::Layout;
    use proptest::prelude::*;

    fn rect(x0: i32, y0: i32, x1: i32, y1: i32) -> Rect {
        Rect::new(x0, y0, x1, y1).unwrap()
    }

    #[test]
    fn startup_profile_nth_window_map_order() {
        let rules = vec![
            StartupRule {
                app_id: "org.example.Term".to_string(),
                title_substring: None,
                rect: rect(0, 0, 4, 6),
                workspace: 1,
                command: Some("term --first".to_string()),
            },
            StartupRule {
                app_id: "org.example.Editor".to_string(),
                title_substring: Some("Workspace".to_string()),
                rect: rect(4, 0, 12, 6),
                workspace: 1,
                command: None,
            },
            StartupRule {
                app_id: "org.example.Term".to_string(),
                title_substring: None,
                rect: rect(6, 0, 12, 6),
                workspace: 2,
                command: Some("term --second".to_string()),
            },
        ];

        assert_eq!(
            resolve_startup(&rules, "org.example.Term", None, 0),
            Some(StartupPlacement {
                rect: rect(0, 0, 4, 6),
                workspace: 1,
            })
        );
        assert_eq!(
            resolve_startup(&rules, "org.example.Term", Some("shell"), 1),
            Some(StartupPlacement {
                rect: rect(6, 0, 12, 6),
                workspace: 2,
            })
        );
        assert_eq!(resolve_startup(&rules, "org.example.Term", None, 2), None);

        // Title substring filtering requires a matching title.
        assert_eq!(resolve_startup(&rules, "org.example.Editor", None, 0), None);
        assert_eq!(
            resolve_startup(&rules, "org.example.Editor", Some("Notes"), 0),
            None
        );
        assert_eq!(
            resolve_startup(&rules, "org.example.Editor", Some("My Workspace"), 0),
            Some(StartupPlacement {
                rect: rect(4, 0, 12, 6),
                workspace: 1,
            })
        );
    }

    #[derive(Debug, Clone, Copy)]
    enum Op {
        Place(u64),
        Resize(u64, Edge, Direction),
        MoveTile(u64, Direction),
        EdgeJump(u64, Direction),
        Remove(u64),
    }

    fn arb_profile() -> impl Strategy<Value = AspectProfile> {
        prop_oneof![
            Just(AspectProfile::SuperUltrawide32x9),
            Just(AspectProfile::Wide21x9),
            Just(AspectProfile::Standard16x9),
        ]
    }

    fn arb_edge() -> impl Strategy<Value = Edge> {
        prop_oneof![
            Just(Edge::Top),
            Just(Edge::Left),
            Just(Edge::Bottom),
            Just(Edge::Right),
        ]
    }

    fn arb_direction() -> impl Strategy<Value = Direction> {
        prop_oneof![
            Just(Direction::Up),
            Just(Direction::Down),
            Just(Direction::Left),
            Just(Direction::Right),
        ]
    }

    fn arb_op() -> impl Strategy<Value = Op> {
        let tile_id = 1u64..=10;
        prop_oneof![
            3 => tile_id.clone().prop_map(Op::Place),
            3 => (tile_id.clone(), arb_edge(), arb_direction())
                .prop_map(|(id, edge, dir)| Op::Resize(id, edge, dir)),
            2 => (tile_id.clone(), arb_direction()).prop_map(|(id, dir)| Op::MoveTile(id, dir)),
            2 => (tile_id.clone(), arb_direction()).prop_map(|(id, dir)| Op::EdgeJump(id, dir)),
            1 => tile_id.prop_map(Op::Remove),
        ]
    }

    fn assert_layout_invariants(layout: &Layout) {
        let bounds = layout.bounds();
        let (min_w, min_h) = layout.min_span();
        let tiles = layout.tiles();

        for (i, tile) in tiles.iter().enumerate() {
            let r = tile.rect;
            assert!(
                bounds.contains_rect(r),
                "tile {:?} rect {:?} out of bounds {:?}",
                tile.id,
                r,
                bounds
            );
            assert!(
                r.width() >= min_w && r.height() >= min_h,
                "tile {:?} rect {:?} smaller than min_span {:?}",
                tile.id,
                r,
                (min_w, min_h)
            );
            for other in &tiles[(i + 1)..] {
                assert_ne!(tile.id, other.id, "duplicate tile id {:?}", tile.id);
                assert!(
                    !r.overlaps(other.rect),
                    "tiles {:?} ({:?}) and {:?} ({:?}) overlap",
                    tile.id,
                    r,
                    other.id,
                    other.rect
                );
            }
        }
    }

    fn run_sequence(profile: AspectProfile, ops: &[Op]) -> (Layout, Vec<bool>) {
        let mut layout = Layout::new(profile);
        let mut outcomes = Vec::with_capacity(ops.len());

        for &op in ops {
            let before = layout.clone();
            let ok = match op {
                Op::Place(id) => match layout.place(TileId(id)) {
                    Ok((next, _)) => {
                        layout = next;
                        true
                    }
                    Err(_) => {
                        assert_eq!(layout, before);
                        false
                    }
                },
                Op::Resize(id, edge, dir) => match layout.resize(TileId(id), edge, dir) {
                    Ok((next, _)) => {
                        layout = next;
                        true
                    }
                    Err(_) => {
                        assert_eq!(layout, before);
                        false
                    }
                },
                Op::MoveTile(id, dir) => match layout.move_tile(TileId(id), dir) {
                    Ok((next, _)) => {
                        layout = next;
                        true
                    }
                    Err(_) => {
                        assert_eq!(layout, before);
                        false
                    }
                },
                Op::EdgeJump(id, dir) => match layout.edge_jump(TileId(id), dir) {
                    Ok((next, _)) => {
                        layout = next;
                        true
                    }
                    Err(_) => {
                        assert_eq!(layout, before);
                        false
                    }
                },
                Op::Remove(id) => match layout.remove(TileId(id)) {
                    Ok(next) => {
                        layout = next;
                        true
                    }
                    Err(_) => {
                        assert_eq!(layout, before);
                        false
                    }
                },
            };
            assert_layout_invariants(&layout);
            outcomes.push(ok);
        }

        (layout, outcomes)
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(128))]

        #[test]
        fn prop_slippery_sequences_preserve_invariants(
            profile in arb_profile(),
            ops in prop::collection::vec(arb_op(), 1..32),
        ) {
            let (first_layout, first_outcomes) = run_sequence(profile, &ops);
            let (second_layout, second_outcomes) = run_sequence(profile, &ops);

            prop_assert_eq!(first_layout, second_layout);
            prop_assert_eq!(first_outcomes, second_outcomes);
        }
    }
}
