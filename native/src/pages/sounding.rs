use crate::gfx::{Color, Rect};
use crate::theme::{font, TEXT, TEXT_TERTIARY};
use crate::ui::{div, paint, row, text, El};
use std::cell::Cell;
use std::rc::Rc;

const BARS: [(f32, f32, f32); 4] = [(7.1, 0.0, 0.62), (9.3, 1.7, 1.0), (6.2, 3.1, 0.74), (8.4, 4.6, 0.9)];
const BAR_W: f32 = 2.5;
const BAR_GAP: f32 = 2.0;
const BARS_W: f32 = BAR_W * 4.0 + BAR_GAP * 3.0;
const BARS_H: f32 = 14.0;
const REST: f32 = 0.2;
const COLOURFUL: f32 = 0.12;
const SEEN_WELL: f32 = 0.5;

#[derive(Clone)]
pub struct Sounding {
    pub id: Option<String>,
    pub level: f32,
    pub lively: bool,
    pub tint: Color,
    pub time: f32,
    pub seen: Rc<Cell<bool>>,
}

impl Default for Sounding {
    fn default() -> Self {
        Self { id: None, level: 0.0, lively: false, tint: TEXT, time: 0.0, seen: Rc::default() }
    }
}

impl Sounding {
    pub fn is(&self, song: &str) -> bool {
        self.id.as_deref() == Some(song)
    }

    pub fn ink(&self, current: bool) -> Color {
        if current {
            self.tint
        } else {
            TEXT
        }
    }

    pub fn place<'a>(&self, current: bool, number: usize, w: f32) -> El<'a> {
        let slot = row().w(w).no_shrink().justify_center();
        if current {
            slot.child(self.bars())
        } else {
            slot.child(text(number.to_string(), font(11.5, TEXT_TERTIARY)))
        }
    }

    pub fn over<'a>(&self, art: El<'a>, size: f32, radius: f32, current: bool) -> El<'a> {
        if !current {
            return art;
        }
        let veil = div().absolute(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).center().bg(Color::BLACK.with_alpha(0.58)).child(self.bars());
        div().size(size, size).no_shrink().radius(radius).clip().child(art).child(veil)
    }

    fn bars<'a>(&self) -> El<'a> {
        let (level, lively, tint, time, seen) = (self.level, self.lively, self.tint, self.time, self.seen.clone());
        paint(move |p, r| {
            seen.set(true);
            for (i, bar) in BARS.iter().enumerate() {
                let h = r.h * (REST + (tall(*bar, time, lively) - REST) * level);
                p.scene.fill(Rect::new(r.x + i as f32 * (BAR_W + BAR_GAP), r.y + r.h - h, BAR_W, h), BAR_W * 0.5, tint);
            }
        })
        .size(BARS_W, BARS_H)
        .no_shrink()
    }
}

fn tall((speed, phase, still): (f32, f32, f32), time: f32, lively: bool) -> f32 {
    if !lively {
        return still;
    }
    let wave = (time * speed + phase).sin() * 0.6 + (time * speed * 0.57 + phase * 2.3).sin() * 0.4;
    0.62 + 0.38 * wave
}

pub fn tint(grid: Option<&[f32]>, theme: Option<Color>) -> Color {
    let spread = |c: &[f32]| c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2]);
    let liveliest = grid.and_then(|g| g.chunks_exact(4).max_by(|a, b| spread(a).total_cmp(&spread(b)))).map(|c| [c[0], c[1], c[2]]);
    let Some([r, g, b]) = liveliest.or(theme.map(|t| [t.r, t.g, t.b])) else { return TEXT };
    if spread(&[r, g, b]) < COLOURFUL {
        return TEXT;
    }
    let top = r.max(g).max(b);
    let mut ink = Color::rgba(r / top, g / top, b / top, 1.0);
    while light(ink) < SEEN_WELL {
        ink = ink.lerp(TEXT, 0.08);
    }
    ink
}

fn light(c: Color) -> f32 {
    c.r * 0.2126 + c.g * 0.7152 + c.b * 0.0722
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grey_covers_stay_white_and_dark_ones_are_lifted() {
        assert_eq!(tint(None, None), TEXT);
        assert_eq!(tint(Some(&[0.3, 0.3, 0.32, 1.0]), None), TEXT);
        for dark in [[0.0, 0.0, 0.3, 1.0], [0.25, 0.0, 0.02, 1.0], [0.1, 0.0, 0.3, 1.0]] {
            let ink = tint(Some(&dark), None);
            assert!(light(ink) >= SEEN_WELL && ink != TEXT);
        }
    }

    #[test]
    fn the_liveliest_colour_of_the_cover_wins() {
        let ink = tint(Some(&[0.5, 0.5, 0.5, 1.0, 0.1, 0.8, 0.2, 1.0]), None);
        assert!(ink.g > ink.r && ink.g > ink.b);
    }

    #[test]
    fn bars_never_leave_their_box() {
        for bar in BARS {
            for step in 0..2000 {
                let h = tall(bar, step as f32 * 0.033, true);
                assert!((0.2..=1.0).contains(&h));
            }
            assert_eq!(tall(bar, 9.0, false), bar.2);
        }
    }

    #[test]
    fn only_the_same_song_is_marked() {
        let now = Sounding { id: Some("a".into()), ..Sounding::default() };
        assert!(now.is("a") && !now.is("b") && !Sounding::default().is("a"));
    }
}
