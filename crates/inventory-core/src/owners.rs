//! Owner groups: the "who put this here" buckets every surface lists
//! records under (docs/vocabulary.md). The scan writes the group into
//! `control.group`; surfaces read it instead of re-deriving it.

use crate::model::ControlRecord;

/// One owner group: id, short label (tabs), and title (headings).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OwnerGroup {
    pub id: &'static str,
    pub label: &'static str,
    pub title: &'static str,
}

/// Owner groups in display order. `all` is a view, not a group, and is not
/// listed.
pub const OWNER_GROUPS: [OwnerGroup; 7] = [
    OwnerGroup {
        id: "mine",
        label: "Yours",
        title: "Installed by you",
    },
    OwnerGroup {
        id: "account",
        label: "Account",
        title: "From your Claude account",
    },
    OwnerGroup {
        id: "plugin",
        label: "From plugins",
        title: "From plugins",
    },
    OwnerGroup {
        id: "harness",
        label: "Built-in",
        title: "Built into clients",
    },
    OwnerGroup {
        id: "distro",
        label: "Distro",
        title: "From your distro",
    },
    OwnerGroup {
        id: "unknown",
        label: "Other",
        title: "Unknown origin",
    },
    OwnerGroup {
        id: "inactive",
        label: "Inactive",
        title: "Inactive: not loaded by any client",
    },
];

/// The group of a record's control evidence. Inactive wins over the
/// installer; account-synced skills (`sync`) have their own group.
pub fn owner_group(control: &ControlRecord) -> &'static str {
    if control.state == "inactive" {
        return "inactive";
    }
    match control.installed_by.as_str() {
        "user" | "skills-cli" => "mine",
        "sync" => "account",
        "plugin" => "plugin",
        "harness" => "harness",
        "distro" => "distro",
        _ => "unknown",
    }
}

impl ControlRecord {
    /// `control.group` when the snapshot has it, else derived from the
    /// other fields (older snapshots).
    pub fn owner_group(&self) -> &str {
        match self.group.as_deref() {
            Some(group) if OWNER_GROUPS.iter().any(|g| g.id == group) => group,
            _ => owner_group(self),
        }
    }
}
