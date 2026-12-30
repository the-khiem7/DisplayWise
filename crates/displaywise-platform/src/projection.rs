//! Projection modes and the command that selects one. No OS calls.

use std::path::{Path, PathBuf};

/// How the displays are used together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProjectionMode {
    /// Only the main display is used.
    PcScreenOnly,
    /// All displays show the same picture.
    Duplicate,
    /// The desktop spans all displays.
    Extend,
    /// Only the other display is used.
    SecondScreenOnly,
}

impl ProjectionMode {
    /// The four modes in the order the panel shows them.
    pub const ALL: [ProjectionMode; 4] = [
        ProjectionMode::PcScreenOnly,
        ProjectionMode::Duplicate,
        ProjectionMode::Extend,
        ProjectionMode::SecondScreenOnly,
    ];

    /// Short label for a button.
    pub fn label(self) -> &'static str {
        match self {
            ProjectionMode::PcScreenOnly => "PC only",
            ProjectionMode::Duplicate => "Duplicate",
            ProjectionMode::Extend => "Extend",
            ProjectionMode::SecondScreenOnly => "Second only",
        }
    }

    /// Command line switch of the display switch program.
    pub fn switch(self) -> &'static str {
        match self {
            ProjectionMode::PcScreenOnly => "/internal",
            ProjectionMode::Duplicate => "/clone",
            ProjectionMode::Extend => "/extend",
            ProjectionMode::SecondScreenOnly => "/external",
        }
    }
}

/// The mode for a display topology id as the display configuration query
/// reports it (`DISPLAYCONFIG_TOPOLOGY_ID`: internal 1, clone 2, extend 4,
/// external 8). `None` for any other value.
pub fn from_topology(id: u32) -> Option<ProjectionMode> {
    match id {
        1 => Some(ProjectionMode::PcScreenOnly),
        2 => Some(ProjectionMode::Duplicate),
        4 => Some(ProjectionMode::Extend),
        8 => Some(ProjectionMode::SecondScreenOnly),
        _ => None,
    }
}

/// File name of the display switch program inside the system folder.
pub const SWITCH_PROGRAM: &str = "DisplaySwitch.exe";

/// The program and arguments that select `mode`, given the system folder.
pub fn command(mode: ProjectionMode, system_dir: &Path) -> (PathBuf, Vec<String>) {
    (
        system_dir.join(SWITCH_PROGRAM),
        vec![mode.switch().to_owned()],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_mode_has_its_switch() {
        let switches: Vec<_> = ProjectionMode::ALL.iter().map(|m| m.switch()).collect();
        assert_eq!(switches, ["/internal", "/clone", "/extend", "/external"]);
    }

    #[test]
    fn labels_are_distinct_and_short() {
        let mut labels: Vec<_> = ProjectionMode::ALL.iter().map(|m| m.label()).collect();
        assert!(labels.iter().all(|l| l.len() <= 12));
        labels.sort_unstable();
        labels.dedup();
        assert_eq!(labels.len(), 4);
    }

    #[test]
    fn topology_ids_map_to_the_four_modes() {
        let got: Vec<_> = [1u32, 2, 4, 8]
            .iter()
            .map(|id| from_topology(*id).unwrap())
            .collect();
        assert_eq!(got, ProjectionMode::ALL);
        for other in [0u32, 3, 16, 0x8000_0000] {
            assert_eq!(from_topology(other), None);
        }
    }

    #[test]
    fn command_joins_folder_and_switch() {
        let (exe, args) = command(ProjectionMode::Extend, Path::new("sys"));
        assert_eq!(exe, Path::new("sys").join("DisplaySwitch.exe"));
        assert_eq!(args, ["/extend"]);
    }
}
