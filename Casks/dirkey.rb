cask "dirkey" do
  version "0.2.1"
  sha256 "085506993a5d8fbb7b6a9c134181b4edf67b00a9fbdb8fdcd12fe385313e516a"

  url "https://github.com/no-vici/dirkey/releases/download/v#{version}/dirkey-macos-universal.tar.gz"
  name "dirkey"
  desc "A minimal, keyboard-first terminal file manager for Linux and macOS"
  homepage "https://github.com/no-vici/dirkey"

  binary "dirkey"
end
