cask "dirkey" do
  arch arm: "aarch64", intel: "x86_64"

  version "0.1.0"
  sha256 arm:   "REPLACE_WITH_ARM64_SHA256",
         intel: "REPLACE_WITH_X86_64_SHA256"

  url "https://github.com/no-vici/dirkey/releases/download/v#{version}/dirkey-macos-#{arch}.tar.gz"
  name "dirkey"
  desc "Minimal, keyboard-first terminal file manager for Linux and macOS"
  homepage "https://github.com/no-vici/dirkey"

  binary "dirkey"

  caveats <<~EOS
    To enable cd-on-quit (Ctrl+G or Q), add a wrapper function to your ~/.zshrc:
      source /path/to/dirkey-cd.sh
  EOS
end
