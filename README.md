# keycast

A keyboard remapper for macOS. Uses the macOS event tap API to intercept
and remap key events at a low level.

## Install

```sh
cargo install --git https://github.com/seblyng/keycast
```

## Setup

Create a config file at `~/.config/keycast/config.toml`:

```toml
[[remap]]
from = "caps_lock"
to = "hyper"

[[remap]]
from = "hyper+enter"
to = "caps_lock"

[[remap]]
from = "cmd+;"
to = "alt+o"

[[remap]]
from = "non_us_backslash"
to = "grave"
```

Then set up the app bundle and launchd service:

```sh
keycast setup
```

After setup, add `Keycast.app` to System Settings > Privacy & Security > Accessibility.

## How to run

```
Usage: keycast <COMMAND>

Commands:
  setup   Set up app bundle and launchd plist
  start   Start the service (runs setup on first run, updates binary otherwise)
  stop    Stop the service
  status  Check if service is running
  help    Print this message or the help of the given subcommand(s)
```

Running `keycast` without a subcommand starts the remapper in the foreground.
