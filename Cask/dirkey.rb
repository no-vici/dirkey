cask "dirkey" do
  version "0.2.0"
  sha256 "c98445e4358d1afd732a40bc85c857eac599f2dbcd2fbc7ca2fa439954fabe84"

  url "https://github.com/no-vici/dirkey/releases/download/v#{version}/dirkey-macos-universal.tar.gz"
  name "dirkey"
  desc "Minimal, keyboard-first terminal file manager for Linux and macOS"
  homepage "https://github.com/no-vici/dirkey"

  binary "dirkey"

  caveats <<~EOS
    To enable cd-on-quit (Ctrl+G or Q), add a wrapper function to your ~/.zshrc:
      source /path/to/dirkey-cd.sh
  EOS
end
