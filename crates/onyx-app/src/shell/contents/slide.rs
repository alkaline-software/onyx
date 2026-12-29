//! An iPhone's three pages turned by a finger: where between them the window
//! stands, how it follows the finger, and how it goes on once let go, as the
//! system's paged views do. The place is a number, 0 for the first and 2 for
//! the last; what draws it is `pages.rs`, and what hears the finger `home.rs`.

use std::time::Instant;

use super::pages::Tab;
use crate::widgets::spring;

/// How fast a finger let go has the page turn whichever side of half way it is,
/// in points a second.
const FLICK: f32 = 260.;

/// Where the pages stand between two of the three.
#[derive(Clone, Copy, Debug)]
pub(super) struct Slide {
    /// The place, and past the first and the last what the finger pulls there.
    at: f32,
    /// Where it set off from: a finger takes it one page either way.
    from: usize,
    /// The first and the last side by side, for a press on the name of one from
    /// the other: what is between them is not what was asked for.
    skips: bool,
    run: Option<Run>,
}

#[derive(Clone, Copy, Debug)]
struct Run {
    since: Instant,
    from: f32,
    speed: f32,
    to: usize,
}

/// The two pages in sight, and how far the second has come in, a share of the
/// width; past an end the second is the first's neighbor and the share is below
/// 0 or over 1.
pub(super) type Pair = (Tab, Tab, f32);

const LAST: f32 = (Tab::ALL.len() - 1) as f32;

/// How far past its end a page is shown for a finger's `pull`, both shares of
/// the width: the curve the scrollers' ends have (`file_view::touch::Stretches`).
fn rubber(pull: f32) -> f32 {
    (1. - 1. / (pull.abs() * 0.55 + 1.)) * pull.signum()
}

impl Slide {
    pub fn held(at: Tab) -> Self {
        Self { at: at as usize as f32, from: at as usize, skips: false, run: None }
    }

    /// Set off for `to` from where a page rests.
    pub fn pressed(at: Tab, to: Tab) -> Self {
        let mut slide = Self { skips: (at as usize).abs_diff(to as usize) > 1, ..Self::held(at) };
        slide.go(to, 0.);
        slide
    }

    fn now(&self) -> f32 {
        let Some(run) = self.run else { return self.at };
        self.path(&run).0
    }

    /// Where a run is, and whether it has come.
    fn path(&self, run: &Run) -> (f32, bool) {
        let t = run.since.elapsed().as_secs_f32();
        spring(run.from, run.to as f32, run.speed, t)
    }

    /// Whether it still has to come to rest; a finger may hold it.
    pub fn moving(&self) -> bool {
        self.run.is_some_and(|run| !self.path(&run).1)
    }

    pub fn is_held(&self) -> bool {
        self.run.is_none()
    }

    pub fn pair(&self) -> Pair {
        let at = self.now();
        if self.skips {
            return (Tab::ALL[0], Tab::ALL[LAST as usize], at / LAST);
        }
        let left = at.floor().clamp(0., LAST - 1.);
        let share = at - left;
        let share = if at < 0. { rubber(at) } else if at > LAST { 1. + rubber(at - LAST) } else { share };
        (Tab::ALL[left as usize], Tab::ALL[left as usize + 1], share)
    }

    /// A finger takes it where it is.
    pub fn catch(&mut self) {
        self.at = self.now();
        if self.run.take().is_some() && !self.skips {
            self.from = self.at.round().clamp(0., LAST) as usize;
        }
    }

    /// The finger's way since, a share of the width: to the left the pages go on.
    pub fn drag(&mut self, by: f32) {
        let to = self.at - by * self.wide();
        let (least, most) = if self.skips { (0., LAST) } else { ((self.from as f32 - 1.).max(0.), (self.from as f32 + 1.).min(LAST)) };
        // Past the first and the last it is held back; past the neighbor it stays.
        self.at = if (least == 0. && to < 0. || most == LAST && to > LAST) && !self.skips { to } else { to.clamp(least, most) };
    }

    /// Let go, going so many points a second across a window so wide.
    pub fn let_go(&mut self, speed: f32, width: f32) -> Tab {
        let side = |up: bool| if self.skips { if up { LAST } else { 0. } } else if up { self.at.ceil() } else { self.at.floor() };
        let to = if self.at <= 0. || self.at >= LAST {
            self.at
        } else if speed.abs() > FLICK {
            side(speed < 0.)
        } else {
            let half = if self.skips { LAST / 2. } else { self.at.floor() + 0.5 };
            side(self.at > half)
        };
        let to = Tab::ALL[to.clamp(0., LAST) as usize];
        self.go(to, -speed / width.max(1.) * self.wide());
        to
    }

    pub fn go(&mut self, to: Tab, speed: f32) {
        let from = self.now();
        // The one between is asked for after all.
        self.skips &= to as usize == 0 || to as usize == Tab::ALL.len() - 1;
        self.run = Some(Run { since: Instant::now(), from, speed, to: to as usize });
        self.at = from;
    }

    fn wide(&self) -> f32 {
        if self.skips { LAST } else { 1. }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    fn dragged(from: Tab, by: &[f32]) -> Slide {
        let mut s = Slide::held(from);
        by.iter().for_each(|d| s.drag(*d));
        s
    }

    #[test]
    fn past_half_it_turns_and_short_of_it_it_goes_back() {
        assert_eq!(dragged(Tab::Recent, &[-0.3, -0.25]).let_go(0., 400.), Tab::Folders);
        assert_eq!(dragged(Tab::Recent, &[-0.45]).let_go(0., 400.), Tab::Recent);
        assert_eq!(dragged(Tab::Assets, &[0.55]).let_go(0., 400.), Tab::Folders);
        // There and back again.
        assert_eq!(dragged(Tab::Recent, &[-0.7, 0.5]).let_go(0., 400.), Tab::Recent);
    }

    #[test]
    fn a_flick_turns_it_and_one_back_calls_it_off() {
        assert_eq!(dragged(Tab::Folders, &[-0.1]).let_go(-900., 400.), Tab::Assets);
        assert_eq!(dragged(Tab::Folders, &[-0.9]).let_go(900., 400.), Tab::Folders);
        assert_eq!(dragged(Tab::Folders, &[0.1]).let_go(900., 400.), Tab::Recent);
    }

    #[test]
    fn it_goes_one_page_and_is_held_back_at_the_ends() {
        let s = dragged(Tab::Recent, &[-0.8, -0.8]);
        assert_eq!(s.pair().2, 0.);
        assert_eq!(s.pair().0, Tab::Folders);
        let mut s = dragged(Tab::Recent, &[0.5]);
        assert!(s.pair().2 > -0.25 && s.pair().2 < -0.1, "{:?}", s.pair());
        assert_eq!(s.let_go(2000., 400.), Tab::Recent);
        let mut s = dragged(Tab::Assets, &[-0.5]);
        assert!(s.pair().2 > 1.1 && s.pair().2 < 1.25);
        assert_eq!(s.let_go(-2000., 400.), Tab::Assets);
    }

    #[test]
    fn from_the_first_to_the_last_shows_nothing_between() {
        let s = Slide::pressed(Tab::Recent, Tab::Assets);
        assert_eq!((s.pair().0, s.pair().1), (Tab::Recent, Tab::Assets));
        assert_eq!(Slide::pressed(Tab::Assets, Tab::Folders).pair().1, Tab::Assets);
    }

    #[test]
    fn it_goes_on_at_the_fingers_pace_and_comes_to_rest() {
        let (a, _) = spring(0.4, 1., 3., 0.);
        let (b, _) = spring(0.4, 1., 3., 0.004);
        assert!((a - 0.4).abs() < 1e-6 && ((b - a) / 0.004 - 3.).abs() < 0.4, "{a} {b}");
        let mut last = 0.4;
        for t in 1..120 {
            let (at, done) = spring(0.4, 1., 3., t as f32 / 120.);
            assert!(at >= last && at <= 1.);
            last = at;
            assert!(!done || at == 1.);
        }
        assert_eq!(last, 1.);
    }
}
