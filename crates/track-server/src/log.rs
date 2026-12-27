use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Something the author should fix even if this LMS let it through.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Warning {
    /// Stable name, for reports and tests, such as "value-too-long".
    pub code: String,
    pub message: String,
}

impl Warning {
    pub(crate) fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }
}

/// One API call, as recorded by the emulator in the player page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CallRecord {
    /// When the course made the call, in UTC.
    pub time: String,
    pub function: String,
    pub arguments: Vec<String>,
    pub returned: String,
    pub error_code: String,
    /// Why the call failed, in plain words. Empty when it succeeded.
    pub diagnostic: String,
    pub warnings: Vec<Warning>,
    /// What the LMS itself did as a result, such as changing the status.
    pub notes: Vec<String>,
    /// Data-model values this call changed.
    pub changes: BTreeMap<String, String>,
}

/// One line of the call log. All text in it comes from the course or package,
/// so show it as text and never as HTML.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogEntry {
    /// Position in the log, from 0.
    pub index: usize,
    /// Counts page loads, from 1.
    pub launch: usize,
    pub sco: String,
    pub attempt: u32,
    #[serde(flatten)]
    pub record: Record,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Record {
    Call(CallRecord),
    /// The course page loaded. `entry` is what `cmi.core.entry` or
    /// `cmi.entry` holds.
    Launched {
        time: String,
        entry: String,
    },
    /// SCORM 2004 sequencing followed a request, or the course's rules did
    /// something. `opened` is the lesson that opens next, if one does.
    Navigation {
        time: String,
        /// Such as "continue", or "choice ITEM-2".
        request: String,
        opened: Option<String>,
        /// What the course's rules did, or why nothing opens.
        notes: Vec<String>,
    },
    /// The course page went away. `finished` is false without an `LMSFinish` or
    /// `Terminate`.
    #[serde(rename_all = "camelCase")]
    Closed {
        time: String,
        finished: bool,
        warnings: Vec<Warning>,
    },
}
