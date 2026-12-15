//! Which panes the window shows. The decision is one small pure function of
//! the content width (in rems, so zooming in moves the breakpoints), of
//! whether a record is open, and of whether the side panel is open, so it
//! can be tested without a window.

/// Content width, in rems of the 16 px base, from which the list and the
/// inspector sit side by side.
pub const TWO_PANES_REM: f32 = 56.0;
/// Content width from which the side panel fits as a third pane beside the
/// list and the inspector.
pub const WIDE_REM: f32 = 90.0;

/// How many columns the window has room for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Columns {
    /// One pane at a time: the list, the open record, or the side panel.
    One,
    /// The list and one more pane: the inspector, or the side panel in its
    /// place.
    Two,
    /// The list, the inspector and the side panel.
    Wide,
}

impl Columns {
    pub fn for_width(width_rem: f32) -> Self {
        if width_rem >= WIDE_REM {
            Columns::Wide
        } else if width_rem >= TWO_PANES_REM {
            Columns::Two
        } else {
            Columns::One
        }
    }

    pub fn single(self) -> bool {
        self == Columns::One
    }
}

/// The panes to draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Panes {
    pub list: bool,
    pub inspector: bool,
    pub side: bool,
}

/// `detail_open`: a record was opened (click, Enter) and not closed (✕,
/// Esc); it only matters in one column. `side_open`: the side panel has
/// something to show. Each narrower level drops the pane furthest from what
/// was opened last, so ✕ (or Esc) always goes back one step.
pub fn panes(columns: Columns, detail_open: bool, side_open: bool) -> Panes {
    match columns {
        Columns::One => Panes {
            list: !detail_open && !side_open,
            inspector: detail_open && !side_open,
            side: side_open,
        },
        Columns::Two => Panes {
            list: true,
            inspector: !side_open,
            side: side_open,
        },
        Columns::Wide => Panes {
            list: true,
            inspector: true,
            side: side_open,
        },
    }
}

/// The list's and the side panel's share of the width. The rest goes to
/// the inspector. Beside one pane, the list keeps about half. Beside two,
/// it keeps a third, and the side panel takes 0.3 of the width. The reader
/// needs room for code, so with it the list and the inspector shrink.
pub fn widths(panes: Panes, reader: bool) -> (f32, f32) {
    match (panes.inspector && panes.side, reader) {
        (true, true) => (0.25, 0.47),
        (true, false) => (0.34, 0.3),
        (false, _) => (0.48, 0.52),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_reader_widens_the_side_panel_when_wide() {
        let wide = panes(Columns::Wide, false, true);
        let (list, side) = widths(wide, true);
        assert!(side > widths(wide, false).1);
        assert!(list < widths(wide, false).0);
        // The inspector still gets a real column.
        assert!(1.0 - list - side >= 0.25);
        // Two columns: the reader takes the inspector's place beside the
        // list.
        let two = panes(Columns::Two, true, true);
        assert_eq!(shown(two), (true, false, true));
        assert_eq!(widths(two, true).0, 0.48);
        // Narrow: the reader is the only pane.
        assert_eq!(shown(panes(Columns::One, true, true)), (false, false, true));
        assert_eq!(
            shown(panes(Columns::One, false, true)),
            (false, false, true)
        );
    }

    fn shown(p: Panes) -> (bool, bool, bool) {
        (p.list, p.inspector, p.side)
    }

    #[test]
    fn breakpoints() {
        assert_eq!(Columns::for_width(44.0), Columns::One);
        assert_eq!(Columns::for_width(TWO_PANES_REM - 0.1), Columns::One);
        assert_eq!(Columns::for_width(TWO_PANES_REM), Columns::Two);
        assert_eq!(Columns::for_width(WIDE_REM - 0.1), Columns::Two);
        assert_eq!(Columns::for_width(WIDE_REM), Columns::Wide);
        // The default 1280 px window minus its side padding, at 100 %:
        // two panes; at 200 % zoom the same window is one column.
        assert_eq!(Columns::for_width((1280.0 - 52.0) / 16.0), Columns::Two);
        assert_eq!(Columns::for_width((1280.0 - 52.0) / 32.0), Columns::One);
        // The minimum window (720 px) is one column.
        assert_eq!(Columns::for_width((720.0 - 52.0) / 16.0), Columns::One);
        // A 1920 px window at 100 % has room for the side panel.
        assert_eq!(Columns::for_width((1920.0 - 52.0) / 16.0), Columns::Wide);
    }

    #[test]
    fn one_column_shows_one_pane_and_steps_back() {
        assert_eq!(
            shown(panes(Columns::One, false, false)),
            (true, false, false)
        );
        assert_eq!(
            shown(panes(Columns::One, true, false)),
            (false, true, false)
        );
        // The side panel opens from the open record and covers it; closing
        // it (detail still open) goes back to the record.
        assert_eq!(shown(panes(Columns::One, true, true)), (false, false, true));
    }

    #[test]
    fn two_columns_put_the_side_panel_in_the_inspectors_place() {
        for detail in [false, true] {
            assert_eq!(
                shown(panes(Columns::Two, detail, false)),
                (true, true, false)
            );
            assert_eq!(
                shown(panes(Columns::Two, detail, true)),
                (true, false, true)
            );
        }
    }

    #[test]
    fn wide_shows_all_three() {
        for detail in [false, true] {
            assert_eq!(
                shown(panes(Columns::Wide, detail, false)),
                (true, true, false)
            );
            assert_eq!(
                shown(panes(Columns::Wide, detail, true)),
                (true, true, true)
            );
        }
    }
}
