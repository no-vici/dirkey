cask "dirkey" do
  version "0.2.0"
  sha256 "f9a547df4b24be5a80ff6f07081f98287d10c36fa13f83f7046a0c49fae3e3cb"

  url "https://github.com/no-vici/dirkey/releases/download/v#{version}/dirkey-macos-universal.tar.gz"
  name "dirkey"
  desc "A minimal, keyboard-first terminal file manager for Linux and macOS"
  homepage "https://github.com/no-vici/dirkey"

  binary "dirkey"
end
