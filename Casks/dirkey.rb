cask "dirkey" do
  version "0.2.1"
  sha256 "2a382c97905b523035ddb9bce9d36ff89733b1eeb6c1de89a9a504b99a00eeed"

  url "https://github.com/no-vici/dirkey/releases/download/v#{version}/dirkey-macos-universal.tar.gz"
  name "dirkey"
  desc "A minimal, keyboard-first terminal file manager for Linux and macOS"
  homepage "https://github.com/no-vici/dirkey"

  binary "dirkey"
end
