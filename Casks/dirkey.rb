cask "dirkey" do
  version "0.2.1"
  sha256 "46215107ebbb801ab1d79fed35ca4ee1ffcafd32ffa5badfc07b32386f0bb898"

  url "https://github.com/no-vici/dirkey/releases/download/v#{version}/dirkey-macos-universal.tar.gz"
  name "dirkey"
  desc "A minimal, keyboard-first terminal file manager for Linux and macOS"
  homepage "https://github.com/no-vici/dirkey"

  binary "dirkey"
end
