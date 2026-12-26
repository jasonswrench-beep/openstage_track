use std::fs;
use std::path::{Path, PathBuf};

use openstage_scenario::{
    Scenario, SessionStep, Step, profiles, read_profile, read_scenario, scenarios,
};
use serde::Serialize;
use track_server::Profile;

use crate::{Track, file_name, lock};

/// Scenarios and profiles to choose from. Text from files is other people's, so
/// show it as text and never as HTML.
#[derive(Clone, Debug, Serialize)]
pub struct Library {
    pub scenarios: Vec<ScenarioEntry>,
    pub profiles: Vec<ProfileEntry>,
    /// Files that were added earlier and can't be read now, and why.
    pub problems: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScenarioEntry {
    pub id: String,
    pub name: String,
    pub description: String,
    /// Whether a person has to play part of it.
    pub needs_person: bool,
    /// Whether it comes from a file that the author added.
    pub added: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct ProfileEntry {
    pub id: String,
    pub name: String,
    pub description: String,
    pub added: bool,
}

/// A file that was added.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Added {
    Scenario { id: String, name: String },
    Profile { id: String, name: String },
}

/// The files that the author added. They are read again whenever they are needed,
/// so a file can be edited while Track is open.
#[derive(Default)]
pub struct Files {
    paths: Vec<PathBuf>,
    /// Where the list is kept for the next start of the program.
    list: Option<PathBuf>,
}

enum Content {
    Scenario(Box<Scenario>),
    Profile(Profile),
}

impl Content {
    fn read(path: &Path) -> Result<Self, String> {
        let problem = |reason: String| format!("{}: {reason}", file_name(path));
        let text = fs::read_to_string(path).map_err(|error| problem(error.to_string()))?;
        let value: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))
            .map_err(|error| problem(format!("this is not valid JSON: {error}")))?;
        let content = if value.get("steps").is_some() {
            read_scenario(&text).map(|scenario| Self::Scenario(Box::new(scenario)))
        } else if value.get("behavior").is_some() {
            read_profile(&text).map(Self::Profile)
        } else {
            Err("a scenario needs \"steps\", and a profile needs \"behavior\"".into())
        };
        content.map_err(problem)
    }

    fn added(&self) -> Added {
        match self {
            Self::Scenario(scenario) => Added::Scenario {
                id: scenario.id.clone(),
                name: scenario.name.clone(),
            },
            Self::Profile(profile) => Added::Profile {
                id: profile.id.clone(),
                name: profile.name.clone(),
            },
        }
    }
}

/// Whether two files can't both be in the lists, because they share an id.
fn clash(one: &Added, other: &Added) -> bool {
    match (one, other) {
        (Added::Scenario { id: one, .. }, Added::Scenario { id: other, .. })
        | (Added::Profile { id: one, .. }, Added::Profile { id: other, .. }) => one == other,
        _ => false,
    }
}

impl Files {
    fn read(&self) -> (Vec<Content>, Vec<String>) {
        let mut contents = Vec::new();
        let mut problems = Vec::new();
        for path in &self.paths {
            match Content::read(path) {
                Ok(content) => contents.push(content),
                Err(problem) => problems.push(problem),
            }
        }
        (contents, problems)
    }

    fn add(&mut self, path: PathBuf) -> Result<Added, String> {
        let added = Content::read(&path)?.added();
        let taken = match &added {
            Added::Scenario { id, .. } => scenarios().iter().any(|built_in| built_in.id == *id),
            Added::Profile { id, .. } => profiles().iter().any(|built_in| built_in.id == *id),
        };
        if taken {
            return Err(format!(
                "{}: its id belongs to one that comes with Track. Give it another.",
                file_name(&path)
            ));
        }
        // A new file takes the place of an older one with the same id.
        self.paths.retain(|other| {
            *other != path
                && !Content::read(other).is_ok_and(|content| clash(&content.added(), &added))
        });
        self.paths.push(path);
        Ok(added)
    }

    fn save(&self) -> Result<(), String> {
        let Some(list) = &self.list else {
            return Ok(());
        };
        let write = || {
            if let Some(folder) = list.parent() {
                fs::create_dir_all(folder)?;
            }
            fs::write(list, serde_json::to_string_pretty(&self.paths)?)
        };
        write().map_err(|error: std::io::Error| {
            format!("Track can't remember this file for next time: {error}.")
        })
    }
}

impl Track {
    /// Keeps the list of added files in a file, and reads the one that is there.
    pub fn remember_files_in(&self, list: PathBuf) {
        let mut files = lock(&self.library);
        let text = fs::read_to_string(&list).unwrap_or_default();
        files.paths = serde_json::from_str(&text).unwrap_or_default();
        files.list = Some(list);
    }

    pub fn library(&self) -> Library {
        let (contents, problems) = lock(&self.library).read();
        let mut library = Library {
            scenarios: scenarios()
                .iter()
                .map(|s| scenario_entry(s, false))
                .collect(),
            profiles: profiles().iter().map(|p| profile_entry(p, false)).collect(),
            problems,
        };
        for content in contents {
            match content {
                Content::Scenario(scenario) => {
                    library.scenarios.push(scenario_entry(&scenario, true));
                }
                Content::Profile(profile) => library.profiles.push(profile_entry(&profile, true)),
            }
        }
        library
    }

    /// Adds a scenario or a profile from a file.
    pub fn add_file(&self, path: PathBuf) -> Result<Added, String> {
        let mut files = lock(&self.library);
        let added = files.add(path)?;
        files.save()?;
        Ok(added)
    }

    pub(crate) fn scenario(&self, id: &str) -> Result<Scenario, String> {
        let (contents, problems) = lock(&self.library).read();
        let added = contents.into_iter().filter_map(|content| match content {
            Content::Scenario(scenario) => Some(*scenario),
            Content::Profile(_) => None,
        });
        let found = scenarios().into_iter().chain(added).find(|s| s.id == id);
        found.ok_or_else(|| missing("scenario", problems))
    }

    pub(crate) fn profile(&self, id: &str) -> Result<Profile, String> {
        let (contents, problems) = lock(&self.library).read();
        let added = contents.into_iter().filter_map(|content| match content {
            Content::Profile(profile) => Some(profile),
            Content::Scenario(_) => None,
        });
        let found = profiles().into_iter().chain(added).find(|p| p.id == id);
        found.ok_or_else(|| missing("profile", problems))
    }
}

/// The file may have been spoiled since it was added, and then the reason helps.
fn missing(kind: &str, problems: Vec<String>) -> String {
    if problems.is_empty() {
        format!("this {kind} is no longer there")
    } else {
        problems.join(" ")
    }
}

fn scenario_entry(scenario: &Scenario, added: bool) -> ScenarioEntry {
    let by_person = |step: &Step| {
        matches!(
            step,
            Step::Session(SessionStep::Learner { actions: None, .. })
        )
    };
    ScenarioEntry {
        id: scenario.id.clone(),
        name: scenario.name.clone(),
        description: scenario.description.clone(),
        needs_person: scenario.steps.iter().any(by_person),
        added,
    }
}

fn profile_entry(profile: &Profile, added: bool) -> ProfileEntry {
    ProfileEntry {
        id: profile.id.clone(),
        name: profile.name.clone(),
        description: profile.description.clone(),
        added,
    }
}
