cask "screepy" do
  version "0.1.2"
  sha256 "0000000000000000000000000000000000000000000000000000000000000000"

  url "https://github.com/erencanucarr/screepy-mac/releases/download/v#{version}/Screepy-#{version}-arm64.zip"
  name "Screepy"
  desc "Screenshot, screen recording, OCR and QR tool"
  homepage "https://github.com/erencanucarr/screepy-mac"

  livecheck do
    url :url
    strategy :github_latest
  end

  depends_on arch: :arm64
  depends_on macos: :sequoia

  app "Screepy.app"
  binary "#{appdir}/Screepy.app/Contents/MacOS/screepy"
  manpage "#{appdir}/Screepy.app/Contents/Resources/man/man1/screepy.1"
  manpage "#{appdir}/Screepy.app/Contents/Resources/man/man1/screepy-cancel.1"
  manpage "#{appdir}/Screepy.app/Contents/Resources/man/man1/screepy-capture.1"
  manpage "#{appdir}/Screepy.app/Contents/Resources/man/man1/screepy-completions.1"
  manpage "#{appdir}/Screepy.app/Contents/Resources/man/man1/screepy-config.1"
  manpage "#{appdir}/Screepy.app/Contents/Resources/man/man1/screepy-config-check.1"
  manpage "#{appdir}/Screepy.app/Contents/Resources/man/man1/screepy-config-edit.1"
  manpage "#{appdir}/Screepy.app/Contents/Resources/man/man1/screepy-config-path.1"
  manpage "#{appdir}/Screepy.app/Contents/Resources/man/man1/screepy-daemon.1"
  manpage "#{appdir}/Screepy.app/Contents/Resources/man/man1/screepy-gif.1"
  manpage "#{appdir}/Screepy.app/Contents/Resources/man/man1/screepy-history.1"
  manpage "#{appdir}/Screepy.app/Contents/Resources/man/man1/screepy-log.1"
  manpage "#{appdir}/Screepy.app/Contents/Resources/man/man1/screepy-mode.1"
  manpage "#{appdir}/Screepy.app/Contents/Resources/man/man1/screepy-open.1"
  manpage "#{appdir}/Screepy.app/Contents/Resources/man/man1/screepy-pin.1"
  manpage "#{appdir}/Screepy.app/Contents/Resources/man/man1/screepy-ping.1"
  manpage "#{appdir}/Screepy.app/Contents/Resources/man/man1/screepy-qr.1"
  manpage "#{appdir}/Screepy.app/Contents/Resources/man/man1/screepy-quit.1"
  manpage "#{appdir}/Screepy.app/Contents/Resources/man/man1/screepy-record.1"
  manpage "#{appdir}/Screepy.app/Contents/Resources/man/man1/screepy-reload.1"
  manpage "#{appdir}/Screepy.app/Contents/Resources/man/man1/screepy-restart.1"
  manpage "#{appdir}/Screepy.app/Contents/Resources/man/man1/screepy-restore-clipboard.1"
  manpage "#{appdir}/Screepy.app/Contents/Resources/man/man1/screepy-screen.1"
  manpage "#{appdir}/Screepy.app/Contents/Resources/man/man1/screepy-scroll.1"
  manpage "#{appdir}/Screepy.app/Contents/Resources/man/man1/screepy-service.1"
  manpage "#{appdir}/Screepy.app/Contents/Resources/man/man1/screepy-setup.1"
  manpage "#{appdir}/Screepy.app/Contents/Resources/man/man1/screepy-stop.1"
  manpage "#{appdir}/Screepy.app/Contents/Resources/man/man1/screepy-text.1"
  manpage "#{appdir}/Screepy.app/Contents/Resources/man/man1/screepy-unpin-all.1"
  manpage "#{appdir}/Screepy.app/Contents/Resources/man/man1/screepy-window.1"
  bash_completion "#{appdir}/Screepy.app/Contents/Resources/completions/screepy.bash"
  zsh_completion "#{appdir}/Screepy.app/Contents/Resources/completions/_screepy"
  fish_completion "#{appdir}/Screepy.app/Contents/Resources/completions/screepy.fish"

  postflight_steps do
    run "/usr/bin/xattr", args: ["-dr", "com.apple.quarantine", "{{appdir}}/Screepy.app"]
  end

  uninstall quit: "dev.screepy.Screepy"

  zap trash: [
    "~/Library/Application Support/screepy",
    "~/Library/Caches/dev.screepy.Screepy",
    "~/Library/HTTPStorages/dev.screepy.Screepy",
    "~/Library/Logs/screepy",
    "~/Library/Preferences/dev.screepy.Screepy.plist",
    "~/Library/Saved Application State/dev.screepy.Screepy.savedState",
  ]

  caveats <<~EOS
    Screepy is signed ad hoc, without an Apple Developer ID. macOS ties the
    Screen Recording and Microphone permissions to the signature, so it asks
    for them again after every update. When the switch under System Settings >
    Privacy & Security > Screen & System Audio Recording is on but Screepy
    still asks, remove the Screepy entry there and allow it again.

    The screenshot and recording folders are not touched by `brew uninstall
    --zap`.
  EOS
end
