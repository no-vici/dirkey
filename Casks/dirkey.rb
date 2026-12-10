cask "dirkey" do
  version "0.2.0"
  sha256 "478e954821d37f01d5af48ed79358d0a45ee5d934bd03103b83e37dff95d918e"

  url "https://github.com/no-vici/dirkey/releases/download/v#{version}/dirkey-macos-universal.tar.gz"
  name "dirkey"
  desc "A minimal, keyboard-first terminal file manager for Linux and macOS"
  homepage "https://github.com/no-vici/dirkey"

  binary "dirkey"
end
