//! Reject filter values no record can have.
//!
//! A typo such as `--client codx` or `--installed-by bogus` used to match
//! nothing and print an empty result with exit status 0, which reads as "you
//! have none". These checks turn it into a usage error that lists the valid
//! values.

use crate::args::{CommonArgs, QueryArgs};
use crate::util::usage_exit;
use std::collections::BTreeSet;

pub(crate) const INSTALLED_BY: [&str; 7] = [
    "user",
    "skills-cli",
    "sync",
    "plugin",
    "harness",
    "distro",
    "unknown",
];
pub(crate) const STATES: [&str; 4] = ["active", "disabled", "installed", "inactive"];
pub(crate) const TRANSPORTS: [&str; 5] = ["stdio", "http", "sse", "webSocket", "unknown"];
pub(crate) const SCOPES: [&str; 2] = ["global", "workspace"];
pub(crate) const OWNERS: [&str; 8] = [
    "mine", "account", "plugins", "plugin", "harness", "distro", "unknown", "inactive",
];

/// Every id a `--client` filter can name: the source registry plus the
/// agents Loadglass can hide (some, like Grok Bot, have no source of their
/// own).
pub(crate) fn known_clients() -> BTreeSet<String> {
    inventory_core::registry_clients()
        .into_iter()
        .map(str::to_owned)
        .chain(
            inventory_core::AGENTS
                .iter()
                .map(|agent| agent.id.to_owned()),
        )
        .collect()
}

/// Check every value against `allowed` (case-insensitive).
pub(crate) fn check_choice(flag: &str, values: &[String], allowed: &[&str]) -> Result<(), String> {
    for value in values {
        if !allowed
            .iter()
            .any(|ok| ok.eq_ignore_ascii_case(value.trim()))
        {
            return Err(unknown(flag, value, &allowed.join(", ")));
        }
    }
    Ok(())
}

/// Check agent ids for `--client`, `--for`, and `--workspace-client`.
pub(crate) fn check_clients(flag: &str, values: &[String]) -> Result<(), String> {
    if values.is_empty() {
        return Ok(());
    }
    let known = known_clients();
    for value in values {
        if !known.contains(&value.trim().to_ascii_lowercase()) {
            let list: Vec<&str> = known.iter().map(String::as_str).collect();
            return Err(unknown(flag, value, &list.join(", ")));
        }
    }
    Ok(())
}

fn unknown(flag: &str, value: &str, valid: &str) -> String {
    format!(
        "unknown value `{}` for {flag}; valid values: {valid}",
        crate::util::clean_text(value)
    )
}

/// `--client`, checked on every command that takes it.
pub(crate) fn common(common: &CommonArgs) -> Result<(), String> {
    check_clients("--client", &common.client)
}

/// Every `query` filter with a closed set of values.
pub(crate) fn query(args: &QueryArgs) -> Result<(), String> {
    common(&args.common)?;
    check_choice("--installed-by", &args.installed_by, &INSTALLED_BY)?;
    check_choice("--state", &args.control_state, &STATES)?;
    check_choice("--transport", &args.transport, &TRANSPORTS)?;
    check_choice("--scope", &args.scope, &SCOPES)
}

/// Run a check and exit with the usage status when it fails.
pub(crate) fn or_exit(result: Result<(), String>) {
    if let Err(message) = result {
        usage_exit(&message);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_owned()).collect()
    }

    #[test]
    fn unknown_clients_are_rejected_with_the_valid_list() {
        assert!(
            check_clients(
                "--client",
                &values(&["claude", "CODEX", "grok-bot", "shared"])
            )
            .is_ok()
        );
        let message = check_clients("--client", &values(&["claude", "nosuch"])).unwrap_err();
        assert!(message.contains("`nosuch`") && message.contains("--client"));
        assert!(message.contains("codex") && message.contains("cursor"));
    }

    #[test]
    fn closed_value_sets_are_checked_case_insensitively() {
        assert!(check_choice("--state", &values(&["Active", "disabled"]), &STATES).is_ok());
        let message =
            check_choice("--installed-by", &values(&["bogus"]), &INSTALLED_BY).unwrap_err();
        assert!(message.contains("skills-cli") && message.contains("distro"));
        assert!(check_choice("--transport", &values(&["webSocket"]), &TRANSPORTS).is_ok());
    }

    #[test]
    fn control_characters_in_a_rejected_value_are_not_echoed() {
        let message = check_clients("--client", &values(&["\x1b[31mx"])).unwrap_err();
        assert!(!message.contains('\x1b'));
    }
}
