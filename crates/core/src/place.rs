//! Where the panel goes. Points, with y growing downwards from the top of the main screen.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Default, Serialize)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}
impl Rect {
    fn center(self) -> (f64, f64) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
    /// 0 when the point is inside.
    fn distance(self, (x, y): (f64, f64)) -> f64 {
        let dx = (self.x - x).max(x - self.x - self.w).max(0.0);
        let dy = (self.y - y).max(y - self.y - self.h).max(0.0);
        dx.hypot(dy)
    }
}

const GAP: f64 = 10.0;
/// The panel never gets larger than this. Must match #card and #text in ui/style.css.
pub const MAX: (f64, f64) = (320.0, 275.0);

/// Where the person dropped the panel: the corner that stays put while the text grows.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Anchor {
    pub x: f64,
    pub y: f64,
    /// `x` is the panel's right edge, not its left one.
    pub right: bool,
    /// `y` is the panel's bottom edge, not its top one.
    pub bottom: bool,
}

/// Holds on to the edges nearest the edges of the screen, so growth goes towards the middle.
pub fn anchor(panel: Rect, screens: &[Rect]) -> Anchor {
    let (cx, cy) = panel.center();
    let (sx, sy) = nearest(panel.center(), screens).center();
    let (right, bottom) = (cx > sx, cy > sy);
    Anchor {
        x: if right { panel.x + panel.w } else { panel.x },
        y: if bottom { panel.y + panel.h } else { panel.y },
        right,
        bottom,
    }
}

/// Top-left corner for a panel the person has placed. If that spot is on no screen now, the nearest
/// screen is used; the anchor itself is not changed, so the panel returns when the screen does.
pub fn fixed(a: Anchor, (w, h): (f64, f64), screens: &[Rect]) -> (f64, f64) {
    let x = if a.right { a.x - w } else { a.x };
    let y = if a.bottom { a.y - h } else { a.y };
    inside((x, y), (w, h), nearest((a.x, a.y), screens), 0.0)
}

/// Top-left corner next to the field: above it, since chat boxes sit at the bottom of the window;
/// below it when there is no room; always inside the screen.
pub fn follow(field: Rect, (w, h): (f64, f64), screens: &[Rect]) -> (f64, f64) {
    let screen = nearest(field.center(), screens);
    // Decided by the largest size, so the panel does not change sides while the text grows.
    let y = if field.y - MAX.1 - GAP >= screen.y {
        field.y - h - GAP
    } else if field.y + field.h + GAP + MAX.1 <= screen.y + screen.h {
        field.y + field.h + GAP
    } else {
        screen.y + GAP
    };
    // Hebrew starts on the right, so line up with the field's right edge.
    inside((field.x + field.w - w, y), (w, h), screen, GAP)
}

fn nearest(point: (f64, f64), screens: &[Rect]) -> Rect {
    let by = |a: &&Rect, b: &&Rect| a.distance(point).total_cmp(&b.distance(point));
    screens.iter().min_by(by).copied().unwrap_or(Rect { x: 0.0, y: 0.0, w: 1440.0, h: 900.0 })
}

fn inside((x, y): (f64, f64), (w, h): (f64, f64), s: Rect, gap: f64) -> (f64, f64) {
    let clamp = |v: f64, lo: f64, hi: f64| v.min(hi).max(lo);
    (clamp(x, s.x + gap, s.x + s.w - w - gap), clamp(y, s.y + gap, s.y + s.h - h - gap))
}

/// A screen on Windows, in pixels. In points each screen keeps its corner and shrinks by its own scale. Screens
/// then never overlap, and every point belongs to one of them.
#[derive(Clone, Copy, Debug)]
pub struct Display {
    pub whole: Rect,
    /// Without the taskbar.
    pub free: Rect,
    pub scale: f64,
}
impl Display {
    pub fn points(&self, r: Rect) -> Rect {
        let (o, s) = (self.whole, self.scale);
        Rect { x: o.x + (r.x - o.x) / s, y: o.y + (r.y - o.y) / s, w: r.w / s, h: r.h / s }
    }
    fn pixels(&self, r: Rect) -> Rect {
        let (o, s) = (self.whole, self.scale);
        Rect { x: o.x + (r.x - o.x) * s, y: o.y + (r.y - o.y) * s, w: r.w * s, h: r.h * s }
    }
    /// By the screen that holds the middle of `r`, or the nearest one.
    pub fn to_points(r: Rect, all: &[Display]) -> Rect {
        let by = |d: &&Display| d.whole.distance(r.center());
        all.iter().min_by(|a, b| by(a).total_cmp(&by(b))).map_or(r, |d| d.points(r))
    }
    pub fn to_pixels(r: Rect, all: &[Display]) -> Rect {
        let by = |d: &&Display| d.points(d.whole).distance(r.center());
        all.iter().min_by(|a, b| by(a).total_cmp(&by(b))).map_or(r, |d| d.pixels(r))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const S: Rect = Rect { x: 0.0, y: 25.0, w: 1440.0, h: 875.0 };
    const LEFT: Rect = Rect { x: -1920.0, y: 0.0, w: 1920.0, h: 1080.0 };
    fn r(x: f64, y: f64, w: f64, h: f64) -> Rect {
        Rect { x, y, w, h }
    }

    #[test]
    fn follows_above_then_below_then_inside() {
        assert_eq!(follow(r(500.0, 800.0, 600.0, 40.0), (400.0, 100.0), &[S]), (700.0, 690.0));
        assert_eq!(follow(r(500.0, 60.0, 600.0, 40.0), (400.0, 100.0), &[S]), (700.0, 110.0));
        assert_eq!(follow(r(-50.0, 30.0, 100.0, 860.0), (400.0, 100.0), &[S]), (10.0, 35.0));
        assert_eq!(follow(r(-300.0, 900.0, 200.0, 30.0), (400.0, 90.0), &[S, LEFT]).0, -500.0);
    }
    #[test]
    fn following_growth_stays_on_one_side() {
        let field = r(500.0, 180.0, 600.0, 40.0);
        let (small, large) = (follow(field, (120.0, 40.0), &[S]), follow(field, MAX, &[S]));
        assert_eq!((small.1, large.1), (230.0, 230.0));
        let field = r(500.0, 800.0, 600.0, 40.0);
        for size in [(120.0, 40.0), (300.0, 90.0), MAX] {
            let (x, y) = follow(field, size, &[S]);
            assert_eq!((x + size.0, y + size.1), (1100.0, 790.0));
        }
    }
    #[test]
    fn a_dropped_panel_grows_from_the_edges_near_the_screen_edge() {
        let a = anchor(r(1200.0, 820.0, 200.0, 40.0), &[S]);
        assert_eq!((a.right, a.bottom), (true, true));
        assert_eq!(fixed(a, (200.0, 40.0), &[S]), (1200.0, 820.0));
        assert_eq!(fixed(a, (400.0, 100.0), &[S]), (1000.0, 760.0));
        let a = anchor(r(20.0, 40.0, 200.0, 40.0), &[S]);
        assert_eq!((a.right, a.bottom), (false, false));
        assert_eq!(fixed(a, (400.0, 100.0), &[S]), (20.0, 40.0));
    }
    #[test]
    fn a_lost_screen_brings_it_back_and_a_returning_one_restores_it() {
        let a = anchor(r(-1800.0, 1000.0, 200.0, 40.0), &[S, LEFT]);
        assert_eq!(fixed(a, (200.0, 40.0), &[S, LEFT]), (-1800.0, 1000.0));
        assert_eq!(fixed(a, (200.0, 40.0), &[S]), (0.0, 860.0));
        assert_eq!(fixed(a, (200.0, 40.0), &[LEFT, S]), (-1800.0, 1000.0));
        assert_eq!(fixed(a, (200.0, 40.0), &[]), (0.0, 860.0));
    }
    #[test]
    fn screens_with_different_scales_keep_apart() {
        let d = |x, y, w, h, scale| Display { whole: r(x, y, w, h), free: r(x, y, w, h - 48.0), scale };
        // A laptop at 200%, a plain screen on its right and one at 150% on its left.
        let all = [d(0.0, 0.0, 3840.0, 2160.0, 2.0), d(3840.0, 300.0, 1920.0, 1080.0, 1.0), d(-2560.0, 0.0, 2560.0, 1440.0, 1.5)];
        assert_eq!(all[0].points(all[0].free), r(0.0, 0.0, 1920.0, 1056.0));
        for pixels in [r(3000.0, 2000.0, 400.0, 60.0), r(3900.0, 320.0, 400.0, 60.0), r(-1060.0, 900.0, 600.0, 90.0)] {
            let points = Display::to_points(pixels, &all);
            assert_eq!(Display::to_pixels(points, &all), pixels);
        }
        assert_eq!(Display::to_points(r(1.0, 2.0, 3.0, 4.0), &[]), r(1.0, 2.0, 3.0, 4.0));
    }
}
