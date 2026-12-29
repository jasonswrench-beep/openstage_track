use std::collections::{BTreeMap, HashMap};

use track_server::{LogEntry, Record};

use crate::lesson::Lesson;
use crate::scenario::{CallTest, Condition, Number, ScreenTest, Setting, ValueTest};
use crate::words::{Function, Vocabulary};

/// Part of the text that must be the same for two screens to count as alike.
/// Clocks, animations and counters make an exact match too much to ask.
const ALIKE: f64 = 0.8;

/// What a condition is tested against.
pub struct Facts<'a> {
    pub words: &'a Vocabulary,
    /// As the package has it, without the scenario's changes.
    pub lesson: &'a Lesson,
    pub values: &'a BTreeMap<String, String>,
    /// The latest visit's part of the log.
    pub log: &'a [LogEntry],
    /// Text on screen, or when the course was closed. Empty if no condition needs it.
    pub screen: &'a str,
    pub last_visit: Option<&'a Visit>,
}

/// How a visit ended.
#[derive(Clone, Debug, Default)]
pub struct Visit {
    pub values: BTreeMap<String, String>,
    pub screen: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Holds {
    Yes,
    No,
    /// The condition can't be tested, and why.
    NotApplicable(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Verdict {
    pub holds: Holds,
    pub expected: String,
    pub actual: Option<String>,
    pub log_index: Option<usize>,
}

impl Verdict {
    fn new(holds: bool, expected: String, actual: impl Into<String>) -> Self {
        Self {
            holds: if holds { Holds::Yes } else { Holds::No },
            expected,
            actual: Some(actual.into()),
            log_index: None,
        }
    }

    fn not_applicable(reason: impl Into<String>) -> Self {
        Self {
            holds: Holds::NotApplicable(reason.into()),
            expected: String::new(),
            actual: None,
            log_index: None,
        }
    }

    fn at(self, log_index: Option<usize>) -> Self {
        Self { log_index, ..self }
    }
}

impl Condition {
    pub fn needs_screen(&self) -> bool {
        match self {
            Self::Screen(_) => true,
            Self::Any(conditions) => conditions.iter().any(Self::needs_screen),
            _ => false,
        }
    }

    pub fn test(&self, facts: &Facts) -> Verdict {
        let verdict = match self {
            Self::Value(test) => facts.value(test),
            Self::Called(test) => facts.called(test, true),
            Self::NotCalled(test) => facts.called(test, false),
            Self::NotWarned(codes) => facts.not_warned(codes),
            Self::NoErrors(wanted) => Ok(facts.no_errors(*wanted)),
            Self::Screen(test) => facts.screen(test),
            Self::PackageSets(setting) => Ok(facts.package_sets(*setting)),
            Self::Any(conditions) => Ok(facts.any(conditions)),
        };
        verdict.unwrap_or_else(Verdict::not_applicable)
    }
}

/// An `Err` says why a condition does not apply.
type Tested = Result<Verdict, String>;

impl Facts<'_> {
    fn get(&self, element: &str) -> String {
        self.words.read(self.values, element)
    }

    fn value(&self, test: &ValueTest) -> Tested {
        let name = self.words.element(&test.element)?;
        let value = self.get(name);
        let value = value.as_str();
        let list = |values: &[String]| values.iter().map(|v| quote(v)).collect::<Vec<_>>();
        let (holds, expected) = if let Some(wanted) = &test.is {
            (value == wanted, format!("is {}", quote(wanted)))
        } else if let Some(wanted) = &test.one_of {
            let holds = wanted.iter().any(|v| v == value);
            (holds, format!("is {}", list(wanted).join(" or ")))
        } else if let Some(unwanted) = &test.none_of {
            let holds = !unwanted.iter().any(|v| v == value);
            (holds, format!("is not {}", list(unwanted).join(" or ")))
        } else if let Some(part) = &test.contains {
            let holds = value.contains(part.as_str());
            (holds, format!("contains {}", quote(part)))
        } else if let Some(empty) = test.empty {
            let expected = if empty { "is empty" } else { "is set" };
            (value.is_empty() == empty, expected.to_string())
        } else if let Some(limit) = &test.at_least {
            let (limit, words) = self.number(limit)?;
            let holds = value.trim().parse().is_ok_and(|v: f64| v >= limit);
            (holds, format!("is at least {words}"))
        } else if let Some(limit) = &test.below {
            let (limit, words) = self.number(limit)?;
            let holds = value.trim().parse().is_ok_and(|v: f64| v < limit);
            (holds, format!("is below {words}"))
        } else {
            let last = self.words.read(&self.last_visit()?.values, name);
            if last.is_empty() {
                return Err(format!("{name} was empty when the learner last left."));
            }
            let wanted = test.same_as_last_visit == Some(true);
            let expected = if wanted { "is still" } else { "is no longer" };
            (
                (value == last) == wanted,
                format!("{expected} {}", quote(&last)),
            )
        };
        // The call that last set the value, so that the results can point to it.
        let setter = self.log.iter().rev().find_map(|entry| match &entry.record {
            Record::Call(call) => {
                let mut changed = call.changes.keys();
                let sets = changed.any(|changed| self.words.depends(name, changed));
                sets.then_some(entry.index)
            }
            _ => None,
        });
        let actual = if value.is_empty() {
            self.words.unset(name).into()
        } else {
            quote(value)
        };
        Ok(Verdict::new(holds, format!("{name} {expected}"), actual).at(setter))
    }

    fn package_sets(&self, setting: Setting) -> Verdict {
        let what = match setting {
            Setting::TimeLimit => "a time limit",
        };
        let sets = self.lesson.sets(setting);
        let actual = if sets { "it does" } else { "it does not" };
        let expected = format!("the package gives this lesson {what}");
        Verdict::new(sets, expected, actual)
    }

    fn number(&self, number: &Number) -> Result<(f64, String), String> {
        match number {
            Number::Fixed(value) => Ok((*value, value.to_string())),
            Number::Element(word) => {
                let name = self.words.element(word)?;
                let value = self.get(name);
                match value.trim().parse() {
                    Ok(number) => Ok((number, format!("{name}, which is {value}"))),
                    Err(_) if value.is_empty() => {
                        Err(format!("The LMS gives this lesson no {name}."))
                    }
                    Err(_) => Err(format!("{name} is not a number: {}.", quote(&value))),
                }
            }
        }
    }

    fn last_visit(&self) -> Result<&Visit, String> {
        self.last_visit
            .ok_or_else(|| "There was no earlier visit.".into())
    }

    fn called(&self, test: &CallTest, wanted: bool) -> Tested {
        let function = self.words.function(&test.function)?;
        let element = match &test.element {
            Some(word) => Some(self.words.element(word)?),
            None => None,
        };
        let found = self.log.iter().find(|entry| match &entry.record {
            Record::Call(call) => {
                let argument = |at: usize| call.arguments.get(at).map(String::as_str);
                let made = match function {
                    Function::Named(name) => call.function == name,
                    Function::Statement { element, .. } => {
                        call.changes.get(element).is_some_and(|v| v == "true")
                    }
                    Function::Request => true,
                };
                made
                    // A call that the LMS refused is an attempt, not a success.
                    && call.error_code == "0"
                    && element.is_none_or(|element| argument(0) == Some(element))
                    && test.value.as_deref().is_none_or(|value| argument(1) == Some(value))
            }
            _ => false,
        });
        let arguments: Vec<_> = element.into_iter().chain(test.value.as_deref()).collect();
        let mut call = match function {
            Function::Named(name) => name.to_string(),
            Function::Statement { verb, .. } => format!("the record store with \"{verb}\""),
            Function::Request => "the record store".into(),
        };
        if !arguments.is_empty() {
            call = format!("{call} with {}", arguments.join(" and "));
        }
        let expected = if wanted {
            format!("the course calls {call}")
        } else {
            format!("the course does not call {call}")
        };
        let actual = if found.is_some() {
            "called"
        } else {
            "not called"
        };
        let index = found.map(|entry| entry.index);
        Ok(Verdict::new(found.is_some() == wanted, expected, actual).at(index))
    }

    fn not_warned(&self, codes: &[String]) -> Tested {
        let known = codes.iter().filter_map(|code| self.words.warning(code));
        let codes: Vec<&str> = known.collect();
        if codes.is_empty() {
            return Err(format!("{} has no such warning.", self.words.standard));
        }
        let found = self.log.iter().find_map(|entry| {
            let warnings = warnings_of(entry).iter();
            let mut wanted = warnings.filter(|warning| codes.contains(&warning.code.as_str()));
            wanted.next().map(|warning| (entry.index, &warning.message))
        });
        let expected = format!("no {} warning", codes.join(" or "));
        Ok(match found {
            Some((index, message)) => Verdict::new(false, expected, message).at(Some(index)),
            None => Verdict::new(true, expected, "none"),
        })
    }

    fn no_errors(&self, wanted: bool) -> Verdict {
        let mut failed = self.log.iter().filter_map(|entry| match &entry.record {
            // The functions that read an error back carry its code too.
            Record::Call(call)
                if call.error_code != "0"
                    && !reads_error(&call.function)
                    && !self
                        .words
                        .harmless_errors
                        .contains(&(call.function.as_str(), call.error_code.as_str())) =>
            {
                Some((entry.index, call))
            }
            _ => None,
        });
        let first = failed.next();
        let expected = if wanted {
            "the LMS accepts every call"
        } else {
            "the LMS refuses a call"
        };
        let actual = match first {
            None => "every call accepted".to_string(),
            Some((_, call)) => {
                let more = match failed.count() {
                    0 => String::new(),
                    more => format!(" ({more} more refused)"),
                };
                let (function, code) = (&call.function, &call.error_code);
                format!("{function} gave error {code}: {}{more}", call.diagnostic)
            }
        };
        Verdict::new(first.is_none() == wanted, expected.into(), actual)
            .at(first.map(|(index, _)| index))
    }

    fn screen(&self, test: &ScreenTest) -> Tested {
        if self.lesson.is_outside() {
            return Err("Track can't see what a lesson on another website shows.".into());
        }
        if let Some(texts) = &test.shows {
            let found = texts
                .iter()
                .find(|text| self.screen.contains(text.as_str()));
            let list: Vec<_> = texts.iter().map(|text| quote(text)).collect();
            let expected = format!("the course shows {}", list.join(" or "));
            let actual = found.map_or("not shown".into(), |text| format!("shows {}", quote(text)));
            return Ok(Verdict::new(found.is_some(), expected, actual));
        }
        let last = &self.last_visit()?.screen;
        if last.is_empty() {
            return Err("The course showed no text when the learner last left.".into());
        }
        let wanted = test.same_as_last_visit == Some(true);
        let alike = likeness(last, self.screen);
        let expected = if wanted {
            "the course shows what the learner last saw"
        } else {
            "the course shows something else than the learner last saw"
        };
        let actual = format!("{:.0}% of the text is the same", alike * 100.0);
        Ok(Verdict::new(
            (alike >= ALIKE) == wanted,
            expected.into(),
            actual,
        ))
    }

    fn any(&self, conditions: &[Condition]) -> Verdict {
        let verdicts: Vec<_> = conditions.iter().map(|c| c.test(self)).collect();
        if let Some(met) = verdicts.iter().find(|v| v.holds == Holds::Yes) {
            return met.clone();
        }
        let failed: Vec<_> = verdicts.iter().filter(|v| v.holds == Holds::No).collect();
        let Some(first) = failed.first() else {
            return verdicts.into_iter().next().expect("checked on reading");
        };
        let join = |texts: Vec<&str>, word: &str| {
            let mut texts = texts;
            texts.dedup();
            texts.join(word)
        };
        let expected = failed.iter().map(|v| v.expected.as_str()).collect();
        let actual = failed.iter().filter_map(|v| v.actual.as_deref()).collect();
        Verdict::new(false, join(expected, ", or "), join(actual, ", ")).at(first.log_index)
    }
}

pub fn warnings_of(entry: &LogEntry) -> &[track_server::Warning] {
    match &entry.record {
        Record::Call(call) => &call.warnings,
        Record::Closed { warnings, .. } => warnings,
        _ => &[],
    }
}

fn reads_error(function: &str) -> bool {
    ["GetLastError", "GetErrorString", "GetDiagnostic"]
        .iter()
        .any(|name| function.ends_with(name))
}

/// Quotes a value, without the bulk of a long one.
fn quote(value: &str) -> String {
    const LONGEST: usize = 100;
    match value.char_indices().nth(LONGEST) {
        Some((end, _)) => {
            let length = value.chars().count();
            format!("\"{}…\" ({length} characters)", &value[..end])
        }
        None => format!("\"{value}\""),
    }
}

/// How much of two texts is the same, from 0 to 1, by the words in them.
fn likeness(a: &str, b: &str) -> f64 {
    let mut counts: HashMap<&str, i32> = HashMap::new();
    for word in a.split_whitespace() {
        *counts.entry(word).or_default() += 1;
    }
    let mut shared = 0;
    for word in b.split_whitespace() {
        if let Some(left) = counts.get_mut(word).filter(|left| **left > 0) {
            *left -= 1;
            shared += 1;
        }
    }
    let longest = a
        .split_whitespace()
        .count()
        .max(b.split_whitespace().count());
    if longest == 0 {
        1.0
    } else {
        f64::from(shared) / longest as f64
    }
}
