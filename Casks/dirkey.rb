cask "dirkey" do
  version "0.2.0"
  sha256 "REPLACE_WITH_TARBALL_SHA256"

  url "https://github.com/no-vici/dirkey/releases/download/v#{version}/dirkey-macos-universal.tar.gz"
  name "dirkey"
  desc "A minimal, keyboard-first terminal file manager for Linux and macOS"
  homepage "https://github.com/no-vici/dirkey"

  binary "dirkey"
end
