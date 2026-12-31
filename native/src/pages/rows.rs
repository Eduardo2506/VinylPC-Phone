use crate::ui::{div, id, sub, El, Id, Ui};

pub const STRIDE: f32 = 50.0;
const GAP: f32 = 2.0;
const SPARE: usize = 10;
const GUESS_TOP: f32 = 180.0;
const GUESS_TALL: f32 = 1200.0;

#[derive(Default)]
struct Spot {
    known: bool,
    top: f32,
    offset: f32,
}

pub struct Rows {
    pub list: Id,
    pub from: usize,
    pub to: usize,
    count: usize,
}

impl Rows {
    pub fn on_screen(ui: &mut Ui, page: Id, key: &str, count: usize) -> Self {
        let list = sub(id(key), 7);
        let offset = ui.scroll_offset(page);
        let view = ui.rect(page);
        let drawn = ui.rect(list);
        let spot = ui.memory::<Spot>(list);
        if let (Some(view), Some(drawn)) = (view, drawn) {
            *spot = Spot { known: true, top: drawn.y - view.y + spot.offset, offset };
        }
        spot.offset = offset;
        let lost = !spot.known;
        let top = if spot.known { spot.top } else { GUESS_TOP };
        let (from, to) = window(offset - top, view.map_or(GUESS_TALL, |v| v.h), count);
        if lost {
            ui.keep_moving();
        }
        Self { list, from, to, count }
    }

    pub fn before<'a>(&self) -> Option<El<'a>> {
        spacer(self.from)
    }

    pub fn after<'a>(&self) -> Option<El<'a>> {
        spacer(self.count - self.to)
    }
}

fn spacer<'a>(rows: usize) -> Option<El<'a>> {
    (rows > 0).then(|| div().h(rows as f32 * STRIDE - GAP).no_shrink())
}

fn window(past: f32, tall: f32, count: usize) -> (usize, usize) {
    let from = ((past / STRIDE).floor().max(0.0) as usize).saturating_sub(SPARE).min(count);
    let to = (((past + tall) / STRIDE).ceil().max(0.0) as usize + SPARE).clamp(from, count);
    (from, to)
}

#[cfg(test)]
mod tests {
    use super::window;

    #[test]
    fn every_row_on_screen_is_drawn_and_few_others() {
        for count in [0, 1, 9, 245, 500] {
            for step in -10..600 {
                let past = step as f32 * 47.0;
                let (from, to) = window(past, 700.0, count);
                assert!(from <= to && to <= count && to - from <= 36);
                for row in 0..count {
                    let y = row as f32 * 50.0 - past;
                    if y < 700.0 && y + 48.0 > 0.0 {
                        assert!((from..to).contains(&row));
                    }
                }
            }
        }
    }
}
