//! Lining widgets up: when one is dropped close to a screen edge or to the
//! edge of another window, it moves the rest of the way.
//!
//! The geometry lives here, free of Win32, so it can be tested; the window
//! code in `windows` watches for a drag that has ended and asks for the
//! position.

use crate::platform::win32::Rect;

/// How close, in physical pixels, a widget has to be to snap.
pub const THRESHOLD: i32 = 14;

/// The position `rect` snaps to, or `None` when it is not close to anything
/// and when it is already in line. Edges of `area` (the screen) are preferred
/// over edges of `others` at equal distance; each axis is decided on its own.
pub fn snap(rect: Rect, area: Rect, others: &[Rect], threshold: i32) -> Option<(i32, i32)> {
    let mut lines_x: Vec<(i32, u8)> = vec![(area.left, 0), (area.right, 0)];
    let mut lines_y: Vec<(i32, u8)> = vec![(area.top, 0), (area.bottom, 0)];
    for other in others {
        lines_x.extend([(other.left, 1), (other.right, 1)]);
        lines_y.extend([(other.top, 1), (other.bottom, 1)]);
    }
    let dx = nearest([rect.left, rect.right], &lines_x, threshold);
    let dy = nearest([rect.top, rect.bottom], &lines_y, threshold);
    match (dx, dy) {
        (None, None) => None,
        (dx, dy) => Some((rect.left + dx.unwrap_or(0), rect.top + dy.unwrap_or(0))),
    }
}

/// How far one of `edges` has to move to sit on one of `lines`, if any is near
/// enough. Negative moves left (or up).
fn nearest(edges: [i32; 2], lines: &[(i32, u8)], threshold: i32) -> Option<i32> {
    lines
        .iter()
        .flat_map(|(line, priority)| edges.iter().map(move |edge| (line - edge, *priority)))
        .filter(|(delta, _)| delta.abs() <= threshold)
        .min_by_key(|(delta, priority)| (delta.abs(), *priority))
        .and_then(|(delta, _)| (delta != 0).then_some(delta))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(left: i32, top: i32, width: i32, height: i32) -> Rect {
        Rect {
            left,
            top,
            right: left + width,
            bottom: top + height,
        }
    }

    fn screen() -> Rect {
        rect(0, 0, 1920, 1040)
    }

    #[test]
    fn a_widget_near_a_screen_edge_sits_flush_against_it() {
        assert_eq!(
            snap(rect(5, 300, 300, 200), screen(), &[], THRESHOLD),
            Some((0, 300))
        );
        assert_eq!(
            snap(rect(1625, 845, 300, 200), screen(), &[], THRESHOLD),
            Some((1620, 840)),
            "right and bottom edges sit flush with the screen"
        );
        assert_eq!(
            snap(rect(700, 3, 300, 200), screen(), &[], THRESHOLD),
            Some((700, 0))
        );
    }

    #[test]
    fn a_widget_near_another_window_lines_up_with_it() {
        let other = rect(300, 200, 280, 160);
        // Left edge 6px short of the other's right edge.
        assert_eq!(
            snap(rect(574, 260, 300, 200), screen(), &[other], THRESHOLD),
            Some((580, 260))
        );
        // Top edge a little below the other's top: raised to match.
        assert_eq!(
            snap(rect(700, 212, 300, 200), screen(), &[other], THRESHOLD),
            Some((700, 200))
        );
        // Bottom edge close to the other's bottom edge.
        assert_eq!(
            snap(rect(700, 148, 300, 200), screen(), &[other], THRESHOLD),
            Some((700, 160))
        );
        // Both axes at once: beside the other, tops level.
        assert_eq!(
            snap(rect(590, 208, 300, 200), screen(), &[other], THRESHOLD),
            Some((580, 200))
        );
    }

    #[test]
    fn the_screen_edge_wins_a_tie_and_the_nearest_line_wins_otherwise() {
        let other = rect(14, 500, 280, 160);
        // 7px from the screen's left edge and 7px from the other's left edge: the screen.
        assert_eq!(
            snap(rect(7, 700, 300, 200), screen(), &[other], THRESHOLD),
            Some((0, 700))
        );
        // Nearer to the other's right edge than to anything else.
        assert_eq!(
            snap(rect(300, 700, 300, 200), screen(), &[other], THRESHOLD),
            Some((294, 700))
        );
    }

    #[test]
    fn far_from_everything_or_already_in_line_nothing_moves() {
        let other = rect(300, 200, 280, 160);
        assert_eq!(
            snap(rect(900, 600, 300, 200), screen(), &[other], THRESHOLD),
            None
        );
        assert_eq!(
            snap(rect(300, 500, 300, 200), screen(), &[other], THRESHOLD),
            None,
            "left edges already level"
        );
        assert_eq!(
            snap(rect(15, 300, 300, 200), screen(), &[], THRESHOLD),
            None,
            "just out of reach"
        );
        assert_eq!(
            snap(rect(5, 300, 300, 200), screen(), &[], 4),
            None,
            "a smaller reach"
        );
    }
}
