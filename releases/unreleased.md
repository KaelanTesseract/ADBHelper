# Unreleased

## Updates

- The update check no longer stops with "Update check failed: http status: 403". ADBHelper now reads the newest version and its files straight from the GitHub release page instead of the GitHub API, which only allows a few requests per hour. Every update is still checked with its SHA-256 checksum and signature before it is installed.
- If GitHub limits requests for a while, ADBHelper now says so in plain words and you can simply try again later.
- If the patch notes cannot be loaded, the update is still shown, with a link to the release page.
