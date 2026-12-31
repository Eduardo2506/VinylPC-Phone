use crate::backend::Backend;
use crate::gfx::{Color, Rect};
use crate::i18n::{day_label, grouped, hour_label, month_letter, month_year, tr_str, weekday_short};
use crate::theme::{bold, font, PILL_ACTIVE, SURFACE, SURFACE_HOVER, TEXT, TEXT_SECONDARY};
use crate::ui::{col, div, icon, id, id_at, image, paint, row, text, text_raw, El, Ui};
use crate::widgets::{filter_capsule, hover};
use vinyl_core::library::stats::{Heard, Period, Stats};

const WIDE: f32 = 760.0;
const COVER: f32 = 42.0;

pub(crate) struct StatsPage {
    period: Period,
    asked: Option<Period>,
    data: Option<Box<Stats>>,
}

impl Default for StatsPage {
    fn default() -> Self {
        Self { period: Period::now(), asked: None, data: None }
    }
}

impl StatsPage {
    pub fn forget(&mut self) {
        self.asked = None;
    }

    pub fn accept(&mut self, data: Box<Stats>) {
        if data.period == self.period {
            self.data = Some(data);
        }
    }

    fn follow(&mut self, ui: &Ui, backend: &Backend) {
        let now = Period::now();
        let monthly = self.period.month.is_some();
        if ui.clicked(id_at("stats-kind", 0)) && !monthly {
            self.period = Period { year: self.period.year, month: if self.period.year == now.year { now.month } else { Some(12) } };
        }
        if ui.clicked(id_at("stats-kind", 1)) && monthly {
            self.period.month = None;
        }
        if ui.clicked(id("stats-back")) && self.can_go_back() {
            self.period = self.period.previous();
        }
        if ui.clicked(id("stats-next")) && self.can_go_on() {
            self.period = self.period.next();
        }
        if self.asked != Some(self.period) {
            self.asked = Some(self.period);
            backend.stats(self.period);
        }
    }

    fn can_go_on(&self) -> bool {
        let now = Period::now();
        !self.period.next().is_after(&Period { year: now.year, month: self.period.month.and(now.month) })
    }

    fn can_go_back(&self) -> bool {
        let Some(first) = self.data.as_ref().and_then(|d| d.first) else { return false };
        !Period { year: first.year, month: self.period.month.and(first.month) }.is_after(&self.period.previous())
    }

    pub fn view<'a>(&mut self, ui: &mut Ui, covers: &mut super::Covers<'_>, left: f32, right: f32, width: f32) -> El<'a> {
        self.follow(ui, covers.backend);
        let label = match self.period.month {
            Some(month) => month_year(month, self.period.year),
            None => self.period.year.to_string(),
        };
        let (back, next) = (self.can_go_back(), self.can_go_on());
        let bar = row()
            .w_full()
            .wrap()
            .align_center()
            .justify_between()
            .gap(12.0)
            .child(filter_capsule(ui, "stats-kind", &["Month", "Year"], usize::from(self.period.month.is_none())))
            .child(row().align_center().gap(8.0).child(arrow(ui, "stats-back", "arrowLeft", back)).child(text_raw(label, bold(15.0, TEXT)).min_w(130.0).justify_center()).child(arrow(ui, "stats-next", "arrowRight", next)));
        let page = col()
            .scroll_y(id("stats-scroll"))
            .w_full()
            .h_full()
            .pad(96.0, right, 128.0, left)
            .gap(16.0)
            .child(text("Your stats", bold(44.0, TEXT).tracking(-0.05)))
            .child(bar);
        let Some(data) = self.data.as_deref().filter(|d| d.period == self.period) else { return page };
        if data.plays == 0 {
            return page.child(card().child(text("Nothing played in this period.", font(14.0, TEXT_SECONDARY)))).child(note());
        }
        let wide = width - left - right >= WIDE;
        let pair = |a: El<'a>, b: El<'a>| {
            if wide {
                row().w_full().align_start().gap(16.0).child(div().grow(1.0).w(0.0).child(a)).child(div().grow(1.0).w(0.0).child(b))
            } else {
                col().w_full().gap(16.0).child(a).child(b)
            }
        };
        let songs = songs(ui, covers, data);
        let artists = artists(covers, data);
        page.child(total(data)).child(pair(songs, artists)).child(pair(weekdays(data), hours(data))).child(note())
    }
}

fn card<'a>() -> El<'a> {
    col().w_full().gap(14.0).pad(18.0, 20.0, 18.0, 20.0).radius(20.0).bg(SURFACE)
}

fn note<'a>() -> El<'a> {
    text("What you play here and on your linked phone counts together.", font(12.0, TEXT_SECONDARY).line_height(1.4))
}

fn arrow<'a>(ui: &mut Ui, name: &'static str, glyph: &'static str, on: bool) -> El<'a> {
    let lit = if on { hover(ui, id(name)) } else { 0.0 };
    div().id(id(name)).size(34.0, 34.0).radius(17.0).center().bg(SURFACE.lerp(SURFACE_HOVER, lit)).opacity(if on { 1.0 } else { 0.35 }).child(icon(glyph, 15.0, TEXT))
}

fn spoken(ms: i64) -> String {
    let minutes = (ms.max(0) + 30_000) / 60_000;
    match (minutes / 60, minutes % 60) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{} h", grouped(h as usize)),
        (h, m) => format!("{} h {m} min", grouped(h as usize)),
    }
}

fn played(heard: &Heard) -> String {
    let times = if heard.plays == 1 { tr_str("1 time").to_string() } else { tr_str("{n} times").replace("{n}", &grouped(heard.plays)) };
    format!("{times} · {}", spoken(heard.ms))
}

fn against(data: &Stats) -> Option<String> {
    let gap = data.total_ms - data.before_ms;
    if data.before_ms == 0 || gap.abs() < 60_000 {
        return None;
    }
    let words = match (data.period.month.is_some(), gap > 0) {
        (true, true) => "{time} more than the month before by this day",
        (true, false) => "{time} less than the month before by this day",
        (false, true) => "{time} more than the year before by this day",
        (false, false) => "{time} less than the year before by this day",
    };
    Some(tr_str(words).replace("{time}", &spoken(gap.abs())))
}

fn total<'a>(data: &Stats) -> El<'a> {
    let fact = |value: String, label: &'static str| col().gap(2.0).child(text_raw(value, bold(19.0, TEXT))).child(text(label, font(12.0, TEXT_SECONDARY)));
    let labels: Vec<String> = if data.period.month.is_some() {
        (0..data.buckets.len()).step_by(7).map(|day| (day + 1).to_string()).collect()
    } else {
        (1..=12).map(month_letter).collect()
    };
    let step = if data.period.month.is_some() { 7 } else { 1 };
    card()
        .child(text("Time listening", font(13.0, TEXT_SECONDARY)))
        .child(text_raw(spoken(data.total_ms), bold(46.0, TEXT).tracking(-0.04)))
        .child_opt(against(data).map(|words| text_raw(words, font(13.0, TEXT_SECONDARY))))
        .child(bars(&data.buckets, labels, step, 92.0))
        .child(
            row()
                .w_full()
                .wrap()
                .gap(30.0)
                .child(fact(grouped(data.plays), "Plays"))
                .child(fact(grouped(data.songs), "Songs"))
                .child(fact(grouped(data.artists), "Artists"))
                .child(fact(data.active_days.to_string(), "Days with music"))
                .child(fact(data.streak.to_string(), "Days in a row"))
                .child_opt(data.biggest_day.map(|(month, day)| fact(day_label(month, day), "Day you listened the most"))),
        )
}

fn bars<'a>(values: &[i64], labels: Vec<String>, step: usize, height: f32) -> El<'a> {
    let most = values.iter().copied().max().unwrap_or(0).max(1) as f32;
    let shares: Vec<f32> = values.iter().map(|v| *v as f32 / most).collect();
    let count = shares.len();
    let chart = paint(move |p, r: Rect| {
        let slot = r.w / count as f32;
        let wide = (slot * 0.68).min(34.0);
        for (k, share) in shares.iter().enumerate() {
            let tall = if *share > 0.0 { (r.h * share).max(4.0) } else { 3.0 };
            let ink = if *share >= 1.0 { Color::WHITE } else { Color::WHITE.with_alpha(if *share > 0.0 { 0.42 } else { 0.1 }) };
            let bar = Rect::new(r.x + slot * k as f32 + (slot - wide) / 2.0, r.y + r.h - tall, wide, tall);
            p.scene.fill(bar, (wide / 2.0).min(tall / 2.0).min(6.0), ink);
        }
    });
    let mut names = row().w_full();
    for (k, label) in labels.into_iter().enumerate() {
        let span = step.min(count - k * step);
        let tag = text_raw(label, font(11.0, TEXT_SECONDARY).lines(1));
        let slot = div().grow(span as f32).w(0.0);
        names = names.child(if step == 1 { slot.flex_row().justify_center().child(tag) } else { slot.child(tag) });
    }
    col().w_full().gap(8.0).child(chart.w_full().h(height)).child(names)
}

fn weekdays<'a>(data: &Stats) -> El<'a> {
    card().child(text("By day of the week", bold(16.0, TEXT))).child(bars(&data.weekdays, (0..7).map(|day| weekday_short(day).to_string()).collect(), 1, 110.0))
}

fn hours<'a>(data: &Stats) -> El<'a> {
    card().child(text("By time of day", bold(16.0, TEXT))).child(bars(&data.hours, [0, 6, 12, 18].into_iter().map(hour_label).collect(), 6, 110.0))
}

fn cover<'a>(covers: &mut super::Covers<'_>, url: &str, glyph: &'static str, round: f32) -> El<'a> {
    let art = if url.is_empty() { None } else { covers.get(url, COVER, COVER) };
    div().size(COVER, COVER).no_shrink().radius(round).clip().center().bg(Color::WHITE.with_alpha(0.06)).child(match art {
        Some(art) => image(art).size(COVER, COVER),
        None => icon(glyph, 18.0, TEXT_SECONDARY),
    })
}

fn line<'a>(place: usize, art: El<'a>, name: String, detail: String, ink: Color) -> El<'a> {
    row()
        .w_full()
        .align_center()
        .gap(12.0)
        .pad(6.0, 8.0, 6.0, 8.0)
        .radius(12.0)
        .child(text_raw((place + 1).to_string(), bold(13.0, TEXT_SECONDARY)).w(18.0).no_shrink())
        .child(art)
        .child(col().grow(1.0).min_w(0.0).gap(3.0).child(text_raw(name, bold(14.0, ink).lines(1))).child(text_raw(detail, font(12.0, TEXT_SECONDARY).lines(1))))
}

fn songs<'a>(ui: &mut Ui, covers: &mut super::Covers<'_>, data: &Stats) -> El<'a> {
    let mut list = col().w_full().gap(2.0);
    for (k, (song, heard)) in data.top_songs.iter().enumerate() {
        let me = id_at("stats-song", k);
        if ui.clicked(me) {
            covers.picked = Some(song.clone());
        }
        let lit = hover(ui, me);
        let current = covers.sounding.is(&song.id);
        let art = cover(covers, &song.thumbnail, "music", 9.0);
        let art = covers.sounding.over(art, COVER, 9.0, current);
        list = list.child(line(k, art, song.title.clone(), format!("{} · {}", song.artist_names(), played(heard)), covers.sounding.ink(current)).id(me).bg(if current { PILL_ACTIVE } else { SURFACE_HOVER.with_alpha(lit) }));
    }
    card().child(text("Most played songs", bold(16.0, TEXT))).child(list.margin(0.0, -8.0, 0.0, -8.0))
}

fn artists<'a>(covers: &mut super::Covers<'_>, data: &Stats) -> El<'a> {
    let mut list = col().w_full().gap(2.0);
    for (k, (name, art, heard)) in data.top_artists.iter().enumerate() {
        let art = cover(covers, art, "artist", COVER / 2.0);
        list = list.child(line(k, art, name.clone(), played(heard), TEXT));
    }
    card().child(text("Artists you listened to the most", bold(16.0, TEXT))).child(list.margin(0.0, -8.0, 0.0, -8.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_is_told_in_hours_and_minutes() {
        assert_eq!([spoken(0), spoken(59 * 60_000), spoken(3_600_000), spoken(5_000_000)], ["0 min", "59 min", "1 h", "1 h 23 min"]);
    }
}
