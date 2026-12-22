//! What goes to Neovim, in the order it was asked for.
//!
//! Neovim takes keys at once but runs other requests when it gets to them, so
//! keys typed right after opening a file could land in the one before. They
//! wait here until the file is open.

use std::collections::VecDeque;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use rmpv::Value;

/// Neovim may be asking something that only a key can answer, so keys don't
/// wait longer than this.
const PATIENCE: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// Keys, the mouse and pasted text.
    Input,
    Request,
    /// Changes what shows, so what follows waits for its answer.
    Switch,
}

#[derive(Debug)]
struct Message {
    id: u64,
    kind: Kind,
    value: Value,
}

#[derive(Debug, Default)]
struct Queue {
    /// Neovim answers requests while it is still loading its configuration.
    is_ready: bool,
    waits_for: Option<u64>,
    messages: VecDeque<Message>,
    /// Waiting took too long while Neovim was still loading.
    lets_input_pass: bool,
    /// Tells a wait from later ones.
    wait: u64,
    is_timed: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct Outbox {
    queue: Arc<Mutex<Queue>>,
    outgoing: Sender<Value>,
}

impl Outbox {
    pub(crate) fn new(outgoing: Sender<Value>) -> Self {
        Self {
            queue: Arc::default(),
            outgoing,
        }
    }

    pub(crate) fn send(&self, id: u64, kind: Kind, value: Value) {
        let mut queue = self.lock();
        let is_input = kind == Kind::Input;
        let is_blocked = queue.waits_for.is_some() || !queue.messages.is_empty();
        let passes = if queue.is_ready {
            !is_blocked
        } else {
            is_input && (queue.lets_input_pass || !is_blocked)
        };
        let message = Message { id, kind, value };
        if passes {
            self.write(&mut queue, message);
            return;
        }
        queue.messages.push_back(message);
        if is_input && !queue.is_timed {
            queue.is_timed = true;
            self.stop_waiting_later(queue.wait);
        }
    }

    pub(crate) fn became_ready(&self) {
        let mut queue = self.lock();
        queue.is_ready = true;
        self.end_wait(&mut queue);
    }

    pub(crate) fn answered(&self, id: u64) {
        let mut queue = self.lock();
        if queue.waits_for == Some(id) {
            self.end_wait(&mut queue);
        }
    }

    fn lock(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn write(&self, queue: &mut Queue, message: Message) {
        if message.kind == Kind::Switch {
            queue.waits_for = Some(message.id);
        }
        // The writer is gone only once Neovim exited, which has its own event.
        self.outgoing.send(message.value).ok();
    }

    /// Sends what waited, up to the next thing to wait for.
    fn end_wait(&self, queue: &mut Queue) {
        queue.waits_for = None;
        queue.wait += 1;
        queue.is_timed = false;
        while queue.waits_for.is_none()
            && let Some(message) = queue.messages.pop_front()
        {
            self.write(queue, message);
        }
        if queue.messages.iter().any(|it| it.kind == Kind::Input) {
            queue.is_timed = true;
            self.stop_waiting_later(queue.wait);
        }
    }

    fn stop_waiting_later(&self, wait: u64) {
        let outbox = self.clone();
        std::thread::spawn(move || {
            std::thread::sleep(PATIENCE);
            outbox.stop_waiting(wait);
        });
    }

    fn stop_waiting(&self, wait: u64) {
        let mut queue = self.lock();
        if queue.wait != wait {
            return;
        }
        if queue.is_ready {
            self.end_wait(&mut queue);
            return;
        }
        queue.lets_input_pass = true;
        let messages = std::mem::take(&mut queue.messages);
        let (input, others) = messages.into_iter().partition(|it| it.kind == Kind::Input);
        queue.messages = others;
        let input: VecDeque<Message> = input;
        for message in input {
            self.write(&mut queue, message);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{Receiver, channel};

    use super::*;

    fn outbox() -> (Outbox, Receiver<Value>) {
        let (sender, receiver) = channel();
        (Outbox::new(sender), receiver)
    }

    fn send(outbox: &Outbox, messages: &[(u64, Kind)]) {
        for (id, kind) in messages {
            outbox.send(*id, *kind, (*id).into());
        }
    }

    fn sent(receiver: &Receiver<Value>) -> Vec<u64> {
        receiver
            .try_iter()
            .filter_map(|value| value.as_u64())
            .collect()
    }

    #[test]
    fn what_follows_a_switch_waits_for_its_answer() {
        let (outbox, receiver) = outbox();
        outbox.became_ready();
        let messages = [
            (1, Kind::Input),
            (2, Kind::Switch),
            (3, Kind::Input),
            (4, Kind::Switch),
            (5, Kind::Request),
        ];
        send(&outbox, &messages);
        assert_eq!(sent(&receiver), [1, 2]);
        outbox.answered(1);
        assert_eq!(sent(&receiver), []);
        outbox.answered(2);
        assert_eq!(sent(&receiver), [3, 4]);
        outbox.answered(4);
        assert_eq!(sent(&receiver), [5]);
    }

    #[test]
    fn requests_wait_for_neovim_to_load_and_keys_only_behind_them() {
        let (outbox, receiver) = outbox();
        send(
            &outbox,
            &[(1, Kind::Input), (2, Kind::Request), (3, Kind::Input)],
        );
        assert_eq!(sent(&receiver), [1]);
        outbox.became_ready();
        assert_eq!(sent(&receiver), [2, 3]);
    }

    #[test]
    fn keys_go_out_when_neovim_does_not_answer() {
        let (outbox, receiver) = outbox();
        send(&outbox, &[(1, Kind::Switch), (2, Kind::Input)]);
        outbox.stop_waiting(0);
        send(&outbox, &[(3, Kind::Input)]);
        assert_eq!(sent(&receiver), [2, 3]);

        outbox.became_ready();
        send(&outbox, &[(4, Kind::Input)]);
        assert_eq!(sent(&receiver), [1]);
        outbox.stop_waiting(0);
        assert_eq!(sent(&receiver), [], "an earlier wait");
        outbox.stop_waiting(1);
        assert_eq!(sent(&receiver), [4]);
    }
}
