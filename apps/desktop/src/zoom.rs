//! Browser-style zoom: one factor scales the whole UI through GPUI's rem
//! size (`window.set_rem_size`). Every length in the view is written in rems
//! of a 16 px base, so changing the rem size rescales text, padding, logos,
//! and row heights together.

/// The rem size at 100 %.
pub const BASE_REM: f32 = 16.0;
pub const MIN: f32 = 0.6;
pub const MAX: f32 = 2.0;
pub const STEP: f32 = 0.1;
pub const DEFAULT: f32 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    In,
    Out,
    Reset,
}

/// Snaps to a 10 % step inside [`MIN`, `MAX`]; anything unusable is 100 %.
pub fn clamp(zoom: f32) -> f32 {
    if !zoom.is_finite() {
        return DEFAULT;
    }
    let snapped = (zoom / STEP).round() * STEP;
    // Round away float noise (1.2000001 → 1.2).
    ((snapped.clamp(MIN, MAX)) * 100.0).round() / 100.0
}

pub fn apply(zoom: f32, command: Command) -> f32 {
    match command {
        Command::In => clamp(zoom + STEP),
        Command::Out => clamp(zoom - STEP),
        Command::Reset => DEFAULT,
    }
}

pub fn percent(zoom: f32) -> u32 {
    (clamp(zoom) * 100.0).round() as u32
}

/// The zoom command for a keystroke, if any. `primary` is Ctrl (or Cmd on
/// macOS). GPUI reports `=` and `+` as typed (`=` with or without Shift
/// on US layouts, `+` on layouts with a dedicated key), and the keypad keys
/// as `add`, `subtract`, and `0` (`kp_` prefix stripped).
pub fn command_for(key: &str, primary: bool) -> Option<Command> {
    if !primary {
        return None;
    }
    match key {
        "=" | "+" | "plus" | "equal" | "add" => Some(Command::In),
        "-" | "_" | "minus" | "subtract" => Some(Command::Out),
        "0" | ")" => Some(Command::Reset),
        _ => None,
    }
}

/// Ctrl + scroll wheel: up zooms in, down zooms out. Tiny trackpad deltas
/// accumulate in `pending` until they reach one notch.
pub fn command_for_scroll(delta_y: f32, pending: &mut f32) -> Option<Command> {
    *pending += delta_y;
    const NOTCH: f32 = 20.0;
    if *pending >= NOTCH {
        *pending = 0.0;
        Some(Command::In)
    } else if *pending <= -NOTCH {
        *pending = 0.0;
        Some(Command::Out)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamps_and_snaps() {
        assert_eq!(clamp(1.0), 1.0);
        assert_eq!(clamp(1.234), 1.2);
        assert_eq!(clamp(0.1), MIN);
        assert_eq!(clamp(9.0), MAX);
        assert_eq!(clamp(f32::NAN), DEFAULT);
        assert_eq!(clamp(f32::INFINITY), DEFAULT);
    }

    #[test]
    fn steps_stay_in_range() {
        let mut zoom = DEFAULT;
        for _ in 0..30 {
            zoom = apply(zoom, Command::In);
        }
        assert_eq!(zoom, MAX);
        for _ in 0..30 {
            zoom = apply(zoom, Command::Out);
        }
        assert_eq!(zoom, MIN);
        assert_eq!(apply(zoom, Command::Reset), DEFAULT);
        assert_eq!(percent(apply(DEFAULT, Command::In)), 110);
        assert_eq!(percent(apply(1.1, Command::In)), 120);
    }

    #[test]
    fn keystroke_variants() {
        for key in ["=", "+", "add", "plus", "equal"] {
            assert_eq!(command_for(key, true), Some(Command::In), "{key}");
        }
        for key in ["-", "_", "subtract", "minus"] {
            assert_eq!(command_for(key, true), Some(Command::Out), "{key}");
        }
        assert_eq!(command_for("0", true), Some(Command::Reset));
        assert_eq!(command_for("=", false), None);
        assert_eq!(command_for("a", true), None);
    }

    #[test]
    fn scroll_accumulates_to_a_notch() {
        let mut pending = 0.0;
        assert_eq!(command_for_scroll(5.0, &mut pending), None);
        assert_eq!(command_for_scroll(16.0, &mut pending), Some(Command::In));
        assert_eq!(pending, 0.0);
        assert_eq!(command_for_scroll(-40.0, &mut pending), Some(Command::Out));
    }
}
