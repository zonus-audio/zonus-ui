//! One-shot timers owned by widgets. The toolkit never reads a clock itself: every entry point
//! that can start or fire a timer takes `now`, so tests run on a made-up clock.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::time::Instant;

use crate::widget::WidgetId;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TimerId(u64);

#[derive(Default)]
pub(crate) struct Timers {
    queue: BinaryHeap<Reverse<(Instant, TimerId)>>,
    owners: HashMap<TimerId, WidgetId>,
    next: u64,
}

impl Timers {
    pub fn start(&mut self, owner: WidgetId, at: Instant) -> TimerId {
        self.next += 1;
        let id = TimerId(self.next);
        self.queue.push(Reverse((at, id)));
        self.owners.insert(id, owner);
        id
    }

    pub fn cancel(&mut self, id: TimerId) {
        self.owners.remove(&id);
    }

    /// The earliest deadline of a timer that is still live.
    pub fn next_deadline(&mut self) -> Option<Instant> {
        while let Some(Reverse((at, id))) = self.queue.peek().copied() {
            if self.owners.contains_key(&id) {
                return Some(at);
            }
            self.queue.pop();
        }
        None
    }

    /// Removes and returns the timers due at `now`, earliest first.
    pub fn take_due(&mut self, now: Instant) -> Vec<(TimerId, WidgetId)> {
        let mut due = Vec::new();
        while let Some(Reverse((at, id))) = self.queue.peek().copied() {
            if at > now {
                break;
            }
            self.queue.pop();
            if let Some(owner) = self.owners.remove(&id) {
                due.push((id, owner));
            }
        }
        due
    }

    /// Drops the timers of removed widgets. They could not fire anyway (the id's generation no
    /// longer matches), but a dead deadline would still wake the event loop.
    pub fn forget(&mut self, removed: impl Fn(WidgetId) -> bool) {
        self.owners.retain(|_, o| !removed(*o));
    }
}
