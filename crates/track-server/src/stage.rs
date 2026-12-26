use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tokio::sync::Notify;

/// Something a learner does in the course, as written in scenario files.
/// `docs/scenarios.md` explains how a target names a part of the course.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "do", deny_unknown_fields, rename_all = "camelCase")]
pub enum Action {
    Click {
        target: String,
        /// What the target says on screen, for reports only.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
        /// Where to click, as fractions of the width and height. The middle if absent.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at: Option<[f64; 2]>,
    },
    /// Fills in a field, replacing what it held.
    Type {
        target: String,
        text: String,
    },
    /// Picks from a drop-down list, by value or by the text shown.
    Choose {
        target: String,
        option: String,
    },
    Press {
        /// As in the browser's `KeyboardEvent.key`, such as "ArrowRight".
        key: String,
        /// The part with the focus if absent.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        target: Option<String>,
    },
    Wait {
        seconds: f64,
    },
    /// Recorded when the learner dragged something. Track can't repeat it.
    Drag {
        target: String,
    },
}

/// What the stage page is asked to do.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum StageCommand {
    /// Opens the player at an address and waits for the course to load.
    Open {
        url: String,
    },
    /// Leaves the course the way a closing window does.
    Close,
    Act {
        action: Action,
    },
    /// Starts noting what the person does in the course.
    Record,
    /// Stops, and answers with what the person did.
    EndRecording,
    /// Answers with the text that is visible in the course.
    Read,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum StageReply {
    Done,
    Recorded { actions: Vec<Action> },
    Text { text: String },
    Failed { problem: String },
}

#[derive(Debug, Serialize)]
pub struct Order {
    id: u64,
    command: StageCommand,
}

#[derive(Debug, Deserialize)]
pub struct Answer {
    id: u64,
    reply: StageReply,
}

#[derive(Default)]
struct State {
    /// Number of the latest order.
    id: u64,
    waiting: Option<StageCommand>,
    reply: Option<StageReply>,
}

/// Passes orders to the page around the player, which asks for them.
#[derive(Default)]
pub struct Stage {
    state: Mutex<State>,
    replied: Condvar,
    ordered: Notify,
}

impl Stage {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Gives an order and waits for its answer. Returns `None` if none comes in
    /// time or `stop` turns true.
    pub fn ask(
        &self,
        command: StageCommand,
        patience: Duration,
        stop: &dyn Fn() -> bool,
    ) -> Option<StageReply> {
        let deadline = Instant::now() + patience;
        let mut state = self.lock();
        state.id += 1;
        state.waiting = Some(command);
        state.reply = None;
        self.ordered.notify_one();
        loop {
            if let Some(reply) = state.reply.take() {
                return Some(reply);
            }
            if stop() || Instant::now() >= deadline {
                state.waiting = None;
                return None;
            }
            // Short, because nothing announces that `stop` turned true.
            let (next, _) = self
                .replied
                .wait_timeout(state, Duration::from_millis(50))
                .unwrap_or_else(PoisonError::into_inner);
            state = next;
        }
    }

    pub fn answer(&self, Answer { id, reply }: Answer) {
        let mut state = self.lock();
        // An answer to an order that was given up on is no longer wanted.
        if id == state.id {
            state.reply = Some(reply);
            self.replied.notify_all();
        }
    }

    /// Waits a while for the next order.
    pub async fn next(&self) -> Option<Order> {
        let wait = async {
            loop {
                {
                    let mut state = self.lock();
                    if let Some(command) = state.waiting.take() {
                        return Order {
                            id: state.id,
                            command,
                        };
                    }
                }
                self.ordered.notified().await;
            }
        };
        tokio::time::timeout(Duration::from_secs(20), wait)
            .await
            .ok()
    }
}
