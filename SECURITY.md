# Security policy

## Reporting a vulnerability

Please report security problems privately, not in a public issue.
Use GitHub's private reporting: open the repository's **Security** tab and
choose **Report a vulnerability**
(<https://github.com/miguelcorderocollar/loadglass/security/advisories/new>).

Include what you found, how to reproduce it, and the version
(`loadglass --version`). Leave out real tokens, private paths and raw config:
redacted examples are enough. You should get a first reply within a week.

## Scope

Loadglass reads agent configuration on your machine, and its `manage`
commands can change it. Issues that matter most:

- a scan or report that exposes secrets (tokens, environment values) it
  should redact;
- a `manage` command that changes or deletes something other than what its
  dry run showed, or acts without `--yes`;
- path handling that lets a skill, plugin or config entry make Loadglass read
  or write outside the places it documents;
- the installer (`install.sh`) or release downloads being tampered with.

## Supported versions

Only the latest release gets fixes.
