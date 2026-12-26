use track_server::Profile;

use crate::scenario::Scenario;

const SCENARIOS: &[&str] = &[
    include_str!("../scenarios/first-launch.json"),
    include_str!("../scenarios/leave-and-resume.json"),
    include_str!("../scenarios/pass.json"),
    include_str!("../scenarios/fail.json"),
    include_str!("../scenarios/incomplete.json"),
    include_str!("../scenarios/time-limit.json"),
    include_str!("../scenarios/abrupt-close.json"),
    include_str!("../scenarios/second-attempt.json"),
    include_str!("../scenarios/learner-name.json"),
];

/// The profile that follows the standard comes first.
const PROFILES: &[&str] = &[
    include_str!("../profiles/standard.json"),
    include_str!("../profiles/strict.json"),
    include_str!("../profiles/lenient.json"),
    include_str!("../profiles/cuts-long-text.json"),
    include_str!("../profiles/core-only.json"),
];

/// Every file in the repository's `profiles` folder. The build script lists them.
const LIBRARY: &[&str] = include!(concat!(env!("OUT_DIR"), "/library.rs"));

/// The scenarios that come with Track, in the order to list them.
pub fn scenarios() -> Vec<Scenario> {
    let read = |text: &&str| read_scenario(text).expect("the tests read every built-in scenario");
    SCENARIOS.iter().map(read).collect()
}

/// The profiles that come with Track, in the order to list them: its own, then the library's.
pub fn profiles() -> Vec<Profile> {
    let read = |text: &&str| read_profile(text).expect("the tests read every library profile");
    let mut profiles = built_in_profiles();
    profiles.extend(LIBRARY.iter().map(read));
    profiles
}

/// Track's own profiles, without the library's.
pub(crate) fn built_in_profiles() -> Vec<Profile> {
    let read = |text: &&str| read_profile(text).expect("the tests read every built-in profile");
    PROFILES.iter().map(read).collect()
}

/// Reads a scenario file. An `Err` tells its author what is wrong with it.
pub fn read_scenario(text: &str) -> Result<Scenario, String> {
    serde_json::from_str(without_mark(text)).map_err(|error| error.to_string())
}

/// Reads a profile file. An `Err` tells its author what is wrong with it.
pub fn read_profile(text: &str) -> Result<Profile, String> {
    let profile: Profile =
        serde_json::from_str(without_mark(text)).map_err(|error| error.to_string())?;
    if profile.id.trim().is_empty() || profile.name.trim().is_empty() {
        return Err("a profile needs an id and a name".into());
    }
    Ok(profile)
}

/// Some Windows editors put an invisible mark at the start of a file.
pub(crate) fn without_mark(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}
