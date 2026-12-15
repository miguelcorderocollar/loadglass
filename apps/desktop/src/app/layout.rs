//! Which panes the window shows. The decision is one small pure function of
//! the content width (in rems, so zooming in moves the breakpoints) and of
//! whether a record is open, so it can be tested without a window and
//! extended for a third pane (the skill reader, the plugin side panel).

/// Content width, in rems of the 16 px base, from which the list and the
/// inspector sit side by side.
pub const TWO_PANES_REM: f32 = 56.0;
/// Content width from which a third pane will fit. Nothing uses the third
/// column yet: [`Columns::Wide`] lays out like [`Columns::Two`].
pub const WIDE_REM: f32 = 90.0;

/// How many columns the window has room for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Columns {
    /// One pane at a time: the list, or the open record full width.
    One,
    /// The list and the inspector.
    Two,
    /// Room for a third pane; today the same as `Two`.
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
}

/// `detail_open`: a record was opened (click, Enter) and not closed (✕,
/// Esc). It only matters in one column; with more, both panes show.
pub fn panes(columns: Columns, detail_open: bool) -> Panes {
    match columns {
        Columns::One => Panes {
            list: !detail_open,
            inspector: detail_open,
        },
        Columns::Two | Columns::Wide => Panes {
            list: true,
            inspector: true,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    }

    #[test]
    fn one_column_shows_the_list_or_the_record() {
        let list = panes(Columns::One, false);
        assert!(list.list && !list.inspector);
        let detail = panes(Columns::One, true);
        assert!(!detail.list && detail.inspector);
    }

    #[test]
    fn two_columns_ignore_the_open_record() {
        for columns in [Columns::Two, Columns::Wide] {
            for open in [false, true] {
                assert_eq!(
                    panes(columns, open),
                    Panes {
                        list: true,
                        inspector: true
                    }
                );
            }
        }
    }
}
