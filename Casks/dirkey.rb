cask "dirkey" do
  version "0.2.0"
  sha256 "0fc471668b30857d837ab6365bb8f67c1dd2dbec802172a0960bcdd46e4cb539"

  url "https://github.com/no-vici/dirkey/releases/download/v#{version}/dirkey-macos-universal.tar.gz"
  name "dirkey"
  desc "A minimal, keyboard-first terminal file manager for Linux and macOS"
  homepage "https://github.com/no-vici/dirkey"

  binary "dirkey"
end
