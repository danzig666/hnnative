//! **Pointer edge glide**, modelled on plx-native's `app::input::EdgeScroll` (GPL-3.0-or-later):
//! a pointer resting in an edge band moves the page after a short dwell, eases in, and goes faster
//! the nearer it is to the very edge, so creeping toward the edge feels like pushing harder.

/// Rest time in a band before anything moves.
pub const DWELL_MS: u32 = 150;
/// The ease-in to full speed after the dwell.
pub const RAMP_MS: u32 = 350;
/// The speed at the band's inner border, as a share of the speed at the very edge.
pub const MIN_SHARE: f32 = 1. / 16.;
/// Keep targets in the compact toolbar clear of the active edge.
pub const BAND: f32 = 26.;
pub const STORY_RATE: f32 = 14.;
pub const TEXT_RATE: f32 = 24.;
const FULL_SPEED_ZONE: f32 = 4.;

/// One axis of the glide: which way it runs and since when.
#[derive(Default)]
pub struct Glide {
    since: Option<(i8, u32)>,
    last: Option<u32>,
}

impl Glide {
    /// One frame at `now` (ms). `side` is the band the pointer is in (`dir`, distance from the edge,
    /// band width), or `None`. Returns the speed share (0..1, already eased in) and the frame's
    /// seconds, or `None` while there is nothing to move.
    pub fn frame(&mut self, side: Option<(i8, f32, f32)>, now: u32) -> Option<(i8, f32, f32)> {
        let dt = self
            .last
            .map_or(0.0, |l| now.wrapping_sub(l).min(100) as f32 / 1000.0);
        self.last = Some(now);
        let Some((dir, from_edge, band)) = side else {
            self.since = None;
            return None;
        };
        let since = match self.since {
            Some((d, s)) if d == dir => s,
            _ => {
                self.since = Some((dir, now));

                now
            }
        };
        let t = now.wrapping_sub(since);
        if t < DWELL_MS {
            return None;
        }
        let ramp = ((t - DWELL_MS) as f32 / RAMP_MS as f32).min(1.0);
        let ramp = ramp * ramp * (3.0 - 2.0 * ramp);
        Some((dir, share(from_edge, band) * ramp, dt))
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Pane {
    Stories,
    Comments,
    Article,
}

/// A fractional row below the top of a viewport. Keep it separate from the
/// integer anchor so long articles and tiny movements retain precision.
#[derive(Default)]
pub struct Offset(pub f32);
impl Offset {
    pub fn advance(&mut self, delta: f32, above: usize, below: usize) -> isize {
        let v = (self.0 + delta).clamp(-(above as f32), below as f32);
        let whole = v.floor();
        self.0 = v - whole;
        whole as isize
    }
    pub fn pixels(&self, height: f32) -> f32 {
        (self.0 * height).round()
    }
}

/// The speed share for a pointer `from_edge` px inside a band `band` px wide.
pub fn share(from_edge: f32, band: f32) -> f32 {
    let depth = ((band - from_edge) / (band - FULL_SPEED_ZONE).max(1.)).clamp(0., 1.);
    MIN_SHARE + (1.0 - MIN_SHARE) * depth * depth
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nearer_the_edge_is_faster_and_nothing_moves_during_the_dwell() {
        assert!(share(0.0, 50.0) > 0.99 && (share(50.0, 50.0) - MIN_SHARE).abs() < 1e-6);
        assert!(share(10.0, 50.0) > share(30.0, 50.0));
        let mut g = Glide::default();
        assert!(g.frame(Some((1, 0.0, 50.0)), 1000).is_none());
        assert!(g.frame(Some((1, 0.0, 50.0)), 1100).is_none());
        let (_, s1, _) = g.frame(Some((1, 0.0, 50.0)), 1200).unwrap();
        let (_, s2, _) = g.frame(Some((1, 0.0, 50.0)), 1600).unwrap();
        assert!(s1 < s2 && s2 > 0.99, "eases in: {s1} {s2}");
        assert!(g.frame(None, 1616).is_none());
        assert!(
            g.frame(Some((1, 0.0, 50.0)), 1632).is_none(),
            "leaving the band restarts the dwell"
        );
    }

    #[test]
    fn edge_speed_range() {
        assert_eq!(STORY_RATE * share(BAND, BAND), 0.875);
        assert_eq!(TEXT_RATE * share(BAND, BAND), 1.5);
        assert_eq!(STORY_RATE * share(3., BAND), 14.);
        assert_eq!(TEXT_RATE * share(0., BAND), 24.);
    }
    #[test]
    fn partial_rows_reverse_and_clamp() {
        let mut p = Offset::default();
        assert_eq!(p.advance(0.25, 0, 3), 0);
        assert_eq!(p.pixels(40.), 10.);
        assert_eq!(p.advance(0.875, 0, 3), 1);
        assert_eq!(p.advance(-0.25, 1, 2), -1);
        assert_eq!(p.pixels(40.), 35.);
        assert_eq!(p.advance(-1., 0, 3), 0);
        assert_eq!(p.0, 0.);
        assert_eq!(p.advance(2., 4, 1), 1);
        assert_eq!(p.0, 0.);
    }
    #[test]
    fn glide_restarts_on_reverse() {
        let mut g = Glide::default();
        g.frame(Some((1, 0., 48.)), 0);
        assert!(g.frame(Some((1, 0., 48.)), 600).is_some());
        assert!(g.frame(Some((-1, 0., 48.)), 610).is_none());
    }
}
