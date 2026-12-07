# Raycast surface boundary

The Raycast extension is a macOS TypeScript/React frontend. It consumes the
versioned sanitized snapshot through the documented CLI contract and owns only
Raycast commands, views, and safe copy/open actions.

The extension will be packaged from this directory as an independent Raycast
artifact. It must not be included in the SwiftPM target or depend on Swift
sources. A future release can publish this directory to a dedicated extension
repository without changing the inventory core contract.
