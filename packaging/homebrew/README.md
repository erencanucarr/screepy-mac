# homebrew-tap

The Homebrew tap for [Screepy](https://github.com/erencanucarr/screepy-mac), the screenshot,
screen recording, OCR and QR tool for macOS (Apple Silicon, macOS 15 or newer).

```sh
brew tap erencanucarr/tap
brew trust --tap erencanucarr/tap      # Homebrew 6 or newer asks for this once
brew install --cask screepy
```

The cask installs `Screepy.app` into `/Applications`, links the `screepy` command, its man
pages and the completions for bash, zsh and fish, and removes the quarantine attribute from
the app.

## Not notarized

Screepy is signed ad hoc, without an Apple Developer ID, and is not notarized. Two things
follow:

- Opened from a plain download, macOS refuses to start it. The cask removes the quarantine
  attribute after installing, so the app from `brew install` starts.
- macOS ties the Screen Recording and Microphone permissions to the signature, and an ad hoc
  signature changes with every build. After every `brew upgrade` Screepy asks for the
  permissions again. When the switch under System Settings > Privacy & Security > Screen &
  System Audio Recording is on but Screepy still asks, remove the Screepy entry there and
  allow it again.

## Updating and removing

```sh
brew upgrade --cask screepy
brew uninstall --cask screepy          # keeps the configuration and the log
brew uninstall --zap --cask screepy    # removes them too
```

Screenshots and recordings stay where they were saved.

## Releasing a new version

`tools/release.sh` in the Screepy repository writes `dist/screepy.rb` with the version and the
SHA-256 of the release archive filled in. The release workflow attaches it to the GitHub
release and prints it in the summary of the run. Copy it to `Casks/screepy.rb` here and commit
it.
