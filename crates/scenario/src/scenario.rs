use serde::{Deserialize, Serialize};
use serde_json::Value;
use track_server::{Action, LessonMode};

/// A learner session as a script. `docs/scenarios.md` explains the file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", try_from = "File")]
pub struct Scenario {
    /// Stable name, for reports and the command line.
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub learner: Option<Learner>,
    #[serde(skip_serializing_if = "Overrides::is_empty")]
    pub course: Overrides,
    pub steps: Vec<Step>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Learner {
    pub id: String,
    /// Written "Last, First", as an LMS sends it.
    pub name: String,
}

/// What the LMS tells the course in this scenario, in place of what the package says.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct Overrides {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mastery_score: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time_limit_seconds: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time_limit_action: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub launch_data: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<LessonMode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub credit: Option<bool>,
}

impl Overrides {
    fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Step {
    Session(SessionStep),
    /// Something the learner does, such as a click.
    Act(Action),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "do", deny_unknown_fields, rename_all = "camelCase")]
pub enum SessionStep {
    Open {
        #[serde(default, skip_serializing_if = "is_default")]
        attempt: Attempt,
    },
    Close {
        /// Ends as a crash or lost connection would, with no goodbye.
        #[serde(default, skip_serializing_if = "is_default")]
        abrupt: bool,
    },
    /// The person plays the course. With `actions`, Track does it instead.
    Learner {
        instructions: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        actions: Option<Vec<Action>>,
    },
    Check(Box<Check>),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Attempt {
    #[default]
    Same,
    New,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Check {
    /// What should be so, as a sentence for the results.
    pub name: String,
    pub that: Condition,
    /// The result when it is not so.
    #[serde(default, skip_serializing_if = "is_default")]
    pub otherwise: Otherwise,
    /// How long it may take to become so.
    #[serde(default, skip_serializing_if = "is_default")]
    pub seconds: f64,
    /// The check is skipped unless this holds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub only_if: Option<Condition>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Otherwise {
    #[default]
    Fail,
    Warning,
    Skip,
}

/// Something that can be true of the course's latest visit.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Condition {
    Value(ValueTest),
    Called(CallTest),
    NotCalled(CallTest),
    /// The log has none of these warnings.
    NotWarned(Vec<String>),
    /// Whether the LMS accepted every call.
    NoErrors(bool),
    Screen(ScreenTest),
    /// The package itself gives the lesson this, whatever the scenario puts in its place.
    PackageSets(Setting),
    Any(Vec<Condition>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Setting {
    TimeLimit,
}

/// Tests a value as the course set it or, once the course is closed, as the LMS
/// saved it. Exactly one of the tests is given.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct ValueTest {
    pub element: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub one_of: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub none_of: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contains: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub empty: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at_least: Option<Number>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub below: Option<Number>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub same_as_last_visit: Option<bool>,
}

/// A number, or an element that holds one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Number {
    Fixed(f64),
    Element(String),
}

/// A call that the course made. What is left out may be anything.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CallTest {
    pub function: String,
    /// The first argument.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub element: Option<String>,
    /// The second argument.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
}

/// Tests the text that the course shows. Exactly one of the two is given.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct ScreenTest {
    /// Any one of these.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shows: Option<Vec<String>>,
    /// Much the same text as when the learner last left.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub same_as_last_visit: Option<bool>,
}

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

/// A scenario file before its steps are read, so that a problem can name its step.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    id: String,
    name: String,
    #[serde(default)]
    description: String,
    learner: Option<Learner>,
    #[serde(default)]
    course: Overrides,
    steps: Vec<Value>,
}

impl TryFrom<File> for Scenario {
    type Error = String;

    fn try_from(file: File) -> Result<Self, String> {
        if file.id.trim().is_empty() || file.name.trim().is_empty() {
            return Err("a scenario needs an id and a name".into());
        }
        let mut steps = Vec::new();
        let mut open = false;
        for (at, step) in file.steps.into_iter().enumerate() {
            let step = read_step(step)
                .and_then(|step| check_order(&step, &mut open).map(|()| step))
                .map_err(|problem| format!("step {}: {problem}", at + 1))?;
            steps.push(step);
        }
        if steps.is_empty() {
            return Err("a scenario needs at least one step".into());
        }
        Ok(Self {
            id: file.id,
            name: file.name,
            description: file.description,
            learner: file.learner,
            course: file.course,
            steps,
        })
    }
}

const SESSION_STEPS: [&str; 4] = ["open", "close", "learner", "check"];

fn read_step(value: Value) -> Result<Step, String> {
    let name = value["do"].as_str().unwrap_or_default();
    let step = if SESSION_STEPS.contains(&name) {
        serde_json::from_value(value).map(Step::Session)
    } else if name.is_empty() {
        return Err("it needs a \"do\" that says what to do".into());
    } else {
        serde_json::from_value(value).map(Step::Act)
    };
    let step = step.map_err(|error| error.to_string())?;
    match &step {
        Step::Session(SessionStep::Check(check)) => {
            check_seconds(check.seconds)?;
            check.that.validate()?;
            check.only_if.as_ref().map_or(Ok(()), Condition::validate)?;
        }
        Step::Session(SessionStep::Learner {
            actions: Some(actions),
            ..
        }) => {
            for action in actions {
                check_action(action)?;
            }
        }
        Step::Act(action) => check_action(action)?,
        Step::Session(_) => {}
    }
    Ok(step)
}

fn check_action(action: &Action) -> Result<(), String> {
    match action {
        Action::Wait { seconds } => check_seconds(*seconds),
        _ => Ok(()),
    }
}

fn check_seconds(seconds: f64) -> Result<(), String> {
    if (0.0..=3600.0).contains(&seconds) {
        Ok(())
    } else {
        Err("seconds must be from 0 to 3600".into())
    }
}

/// Follows whether the course is open, because most steps need it to be.
fn check_order(step: &Step, open: &mut bool) -> Result<(), String> {
    match step {
        Step::Session(SessionStep::Open { .. }) if *open => {
            Err("the course is already open, so close it first".into())
        }
        Step::Session(SessionStep::Open { .. }) => {
            *open = true;
            Ok(())
        }
        Step::Session(SessionStep::Check(_)) => Ok(()),
        _ if !*open => Err("the course is not open here, so open it first".into()),
        Step::Session(SessionStep::Close { .. }) => {
            *open = false;
            Ok(())
        }
        _ => Ok(()),
    }
}

impl Condition {
    fn validate(&self) -> Result<(), String> {
        match self {
            Self::Value(test) => {
                let tests = [
                    test.is.is_some(),
                    test.one_of.is_some(),
                    test.none_of.is_some(),
                    test.contains.is_some(),
                    test.empty.is_some(),
                    test.at_least.is_some(),
                    test.below.is_some(),
                    test.same_as_last_visit.is_some(),
                ];
                if test.element.is_empty() {
                    Err("\"value\" needs an \"element\"".into())
                } else if tests.into_iter().filter(|given| *given).count() != 1 {
                    Err("\"value\" needs exactly one test, such as \"is\"".into())
                } else {
                    Ok(())
                }
            }
            Self::Called(test) | Self::NotCalled(test) if test.function.is_empty() => {
                Err("a call needs a \"function\"".into())
            }
            Self::Screen(test) if test.shows.is_some() == test.same_as_last_visit.is_some() => {
                Err("\"screen\" needs either \"shows\" or \"sameAsLastVisit\"".into())
            }
            Self::Any(conditions) if conditions.is_empty() => {
                Err("\"any\" needs at least one condition".into())
            }
            Self::Any(conditions) => conditions.iter().try_for_each(Self::validate),
            _ => Ok(()),
        }
    }
}
