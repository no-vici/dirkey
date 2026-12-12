cask "dirkey" do
  version "0.2.0"
  sha256 "357bb96ac2aa14b3c8e351c8bf2d60580a77f9b5343d57a229516925f23e46ab"

  url "https://github.com/no-vici/dirkey/releases/download/v#{version}/dirkey-macos-universal.tar.gz"
  name "dirkey"
  desc "A minimal, keyboard-first terminal file manager for Linux and macOS"
  homepage "https://github.com/no-vici/dirkey"

  binary "dirkey"
end
