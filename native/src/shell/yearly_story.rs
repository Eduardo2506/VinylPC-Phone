use crate::ui::Curve;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Chapter {
    Intro,
    Part,
    Minutes,
    Artist,
    Artists,
    Streak,
    Songs,
    Song,
    Albums,
    Album,
    Genre,
    Card,
}

impl Chapter {
    pub fn seconds(self) -> f32 {
        use Chapter::*;
        match self {
            Intro => 13.2,
            Part => 4.6,
            Minutes => 10.2,
            Artist => 10.0,
            Artists => 6.4,
            Streak => 6.0,
            Songs => 7.6,
            Song => 7.4,
            Albums => 5.4,
            Album => 7.2,
            Genre => 9.0,
            Card => 6.0,
        }
    }

    fn beats(self) -> &'static [f32] {
        use Chapter::*;
        match self {
            Intro => &[1.4, 6.8, 10.8],
            Part => &[1.5],
            Minutes => &[1.6, 4.4, 7.2],
            Artist => &[1.4, 6.6],
            Artists => &[2.0],
            Streak => &[1.8],
            Songs => &[1.6, 5.0],
            Song => &[1.9],
            Albums => &[2.2],
            Album => &[2.0],
            Genre => &[1.6, 6.2],
            Card => &[3.0],
        }
    }
}

pub(super) fn part(t: f32, from: f32, to: f32) -> f32 {
    ((t - from) / (to - from)).clamp(0.0, 1.0)
}

pub(super) fn into(t: f32, from: f32, long: f32) -> f32 {
    let x = 1.0 - part(t, from, from + long);
    1.0 - x * x * x * x
}

pub(super) fn gone(t: f32, from: f32, long: f32) -> f32 {
    let x = part(t, from, from + long);
    x * x * (0.35 + 0.65 * x)
}

pub(super) fn moved(t: f32, from: f32, long: f32) -> f32 {
    let x = part(t, from, from + long);
    x * x * x * (x * (x * 6.0 - 15.0) + 10.0)
}

pub(super) fn ease_back(t: f32) -> f32 {
    let x = t - 1.0;
    1.0 + 2.2 * x * x * x + 1.2 * x * x
}

#[derive(Default)]
pub(super) struct Story {
    pub chapters: Vec<Chapter>,
    pub starts: Vec<f32>,
    pub at: f32,
    pub paused: bool,
    glide: Option<(f32, f32, f32, f32)>,
}

impl Story {
    pub fn set(&mut self, chapters: Vec<Chapter>) {
        if self.chapters == chapters {
            return;
        }
        let here = self.chapters.get(self.index()).map(|c| (*c, self.at - self.starts[self.index()]));
        self.starts = chapters.iter().scan(0.0, |at, c| Some(std::mem::replace(at, *at + c.seconds()))).collect();
        self.chapters = chapters;
        if let Some((chapter, local)) = here {
            self.at = self.chapters.iter().position(|c| *c == chapter).map_or(0.0, |i| self.starts[i] + local);
            self.glide = None;
        }
    }

    pub fn index(&self) -> usize {
        self.starts.iter().rposition(|s| self.at >= *s).unwrap_or(0)
    }

    pub fn progress(&self, i: usize) -> f32 {
        part(self.at, self.starts[i], self.starts[i] + self.chapters[i].seconds())
    }

    pub fn step(&mut self, dt: f32) {
        if let Some((from, to, spent, long)) = &mut self.glide {
            *spent += dt;
            let k = (*spent / *long).min(1.0);
            self.at = *from + (*to - *from) * Curve::FastOutSlowIn.at(k);
            if k >= 1.0 {
                self.glide = None;
            }
        } else if !self.paused {
            self.at += dt;
        }
    }

    pub fn toggle(&mut self) {
        self.paused = !self.paused;
    }

    pub fn restart(&mut self) {
        (self.at, self.paused, self.glide) = (0.0, false, None);
    }

    fn go(&mut self, to: f32) {
        self.paused = false;
        self.glide = Some((self.at, to, 0.0, (0.45 + 0.06 * (to - self.at).abs()).clamp(0.5, 1.1)));
    }

    fn heading(&self) -> f32 {
        self.glide.map_or(self.at, |g| g.1)
    }

    pub fn next(&mut self) {
        let from = self.heading();
        let spots = self.chapters.iter().zip(&self.starts).flat_map(|(c, start)| c.beats().iter().map(move |b| start + b));
        if let Some(to) = spots.into_iter().find(|t| *t > from + 0.05) {
            self.go(to);
        }
    }

    pub fn back(&mut self) {
        let from = self.heading();
        let Some(i) = self.starts.iter().rposition(|s| from >= *s) else { return };
        let settled = |i: usize| self.starts[i] + self.chapters[i].beats()[0];
        let to = if from > settled(i) + 0.7 { settled(i) } else if i > 0 { settled(i - 1) } else { 0.0 };
        self.go(to);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settle(story: &mut Story) {
        (0..200).for_each(|_| {
            if story.glide.is_some() {
                story.step(0.02);
            }
        });
    }

    #[test]
    fn taps_walk_from_beat_to_beat_and_back() {
        let mut story = Story::default();
        story.set(vec![Chapter::Intro, Chapter::Part, Chapter::Card]);
        assert_eq!(story.starts, vec![0.0, 13.2, 13.2 + 4.6]);
        for wanted in [1.4, 6.8, 10.8, 14.7, 20.8, 20.8] {
            story.next();
            settle(&mut story);
            assert!((story.at - wanted).abs() < 0.01, "{} {wanted}", story.at);
        }
        story.back();
        settle(&mut story);
        assert!((story.at - 14.7).abs() < 0.01);
        story.toggle();
        story.step(1.0);
        assert!((story.at - 14.7).abs() < 0.01);
    }

    #[test]
    fn a_late_chapter_does_not_move_the_one_on_screen() {
        let mut story = Story::default();
        story.set(vec![Chapter::Intro, Chapter::Albums, Chapter::Card]);
        story.at = 13.2 + 5.4 + 2.0;
        story.set(vec![Chapter::Intro, Chapter::Albums, Chapter::Genre, Chapter::Card]);
        assert_eq!(story.chapters[story.index()], Chapter::Card);
        assert!((story.at - story.starts[3] - 2.0).abs() < 0.01);
    }

    #[test]
    fn curves_start_and_land_where_they_should() {
        for curve in [into as fn(f32, f32, f32) -> f32, gone, moved] {
            assert!(curve(0.0, 1.0, 1.0).abs() < 1e-5 && (curve(3.0, 1.0, 1.0) - 1.0).abs() < 1e-5);
        }
        assert!(ease_back(0.0).abs() < 1e-5 && (ease_back(1.0) - 1.0).abs() < 1e-5);
    }
}
