//! Renderer port #1 of the tree this one comes from (`VICTORY_PORT_CONSTANTS`,
//! off by default there): it opened one title's graphics reservation, found
//! by what that title's own start-up code does, as the card's memory. That
//! knowledge is the title's and is not kept in this repository, so the port
//! is always off here; the functions stay so that their callers in the
//! generic paths need no change.

use crate::inplace::Placed;

/// No placement: the port is never on.
pub(crate) fn place_for(_start: u64, _len: u64, _window: bool) -> Option<Placed> {
    None
}

/// Nothing is forgotten: nothing was taken.
pub(crate) fn forget(_at: usize, _len: usize) {}

/// Nothing to note.
pub(crate) fn filled(_src: usize, _len: usize) {}

/// Nothing to note.
pub(crate) fn copied(_dst: usize, _src: usize, _len: usize) {}

/// Nothing to report.
pub(crate) fn log(_frames: f64) {}
