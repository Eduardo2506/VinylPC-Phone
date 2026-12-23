mod bars;
pub mod mix;
pub mod plan;
pub mod rhythm;
mod side;
mod stretch;
pub mod style;
#[cfg(test)]
pub(crate) mod tests;

use super::stream::StreamBuffer;
use plan::{Plan, Song};
use rhythm::Rhythm;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, Mutex, Weak};
use style::Style;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Taste {
    pub scale: f32,
    pub speed_up: f32,
    pub always: bool,
    pub stunts: bool,
    pub style: Option<Style>,
}

impl Default for Taste {
    fn default() -> Self {
        Self { scale: 1.0, speed_up: 0.04, always: true, stunts: true, style: None }
    }
}

type Known = Arc<Mutex<Vec<(Weak<StreamBuffer>, Option<Arc<Rhythm>>)>>>;

#[derive(Default)]
enum State {
    #[default]
    Idle,
    Waiting(Receiver<Option<Plan>>),
    Ready(Option<Plan>),
}

#[derive(Default)]
pub struct Desk {
    known: Known,
    state: State,
    taste: Option<Taste>,
    tries: u8,
}

const TRIES: u8 = 4;
const HEAD_START: f64 = 1_500.0;

impl Desk {
    pub fn forget(&mut self) {
        self.state = State::Idle;
        self.tries = 0;
    }

    #[cfg(test)]
    pub fn waiting(&self) -> bool {
        matches!(self.state, State::Waiting(_))
    }

    pub fn give_up(&mut self) {
        self.state = State::Ready(None);
    }

    pub fn again(&mut self) {
        self.tries += 1;
        self.state = if self.tries < TRIES { State::Idle } else { State::Ready(None) };
    }

    pub fn plan(&mut self, out: (&Arc<StreamBuffer>, f64), inc: (&Arc<StreamBuffer>, f64), taste: Taste, now: f64, hurry: bool) -> Option<Plan> {
        if self.taste != Some(taste) {
            self.taste = Some(taste);
            self.forget();
        }
        if matches!(self.state, State::Idle) {
            self.state = State::Waiting(self.ask((out.0.clone(), out.1), (inc.0.clone(), inc.1), taste, now + HEAD_START));
        }
        if let State::Waiting(answer) = &self.state {
            match answer.try_recv() {
                Ok(plan) => self.state = State::Ready(plan),
                Err(TryRecvError::Disconnected) => self.state = State::Ready(None),
                Err(TryRecvError::Empty) if hurry => {
                    let bare = |ms| Song { ms, rhythm: None };
                    self.state = State::Ready(plan::plan(bare(out.1), bare(inc.1), &taste, now));
                }
                Err(TryRecvError::Empty) => {}
            }
        }
        if let State::Ready(plan) = &self.state { *plan } else { None }
    }

    fn ask(&self, out: (Arc<StreamBuffer>, f64), inc: (Arc<StreamBuffer>, f64), taste: Taste, earliest: f64) -> Receiver<Option<Plan>> {
        let (send, answer) = mpsc::channel();
        let known = self.known.clone();
        std::thread::spawn(move || {
            let (a, b) = (study(&known, &out.0), study(&known, &inc.0));
            let song = |ms: f64, rhythm: &Option<Arc<Rhythm>>| rhythm.as_ref().map_or(ms, |r| r.ms);
            let out = Song { ms: song(out.1, &a), rhythm: a.as_deref() };
            let inc = Song { ms: song(inc.1, &b), rhythm: b.as_deref() };
            let _ = send.send(plan::plan(out, inc, &taste, earliest));
        });
        answer
    }
}

fn study(known: &Known, buffer: &Arc<StreamBuffer>) -> Option<Arc<Rhythm>> {
    let mut known = known.lock().ok()?;
    known.retain(|k| k.0.strong_count() > 0);
    if let Some(found) = known.iter().find(|k| std::ptr::eq(k.0.as_ptr(), Arc::as_ptr(buffer))) {
        return found.1.clone();
    }
    let rhythm = super::decode::listen(buffer).map(Arc::new);
    if !buffer.dropped() {
        known.push((Arc::downgrade(buffer), rhythm.clone()));
    }
    rhythm
}
