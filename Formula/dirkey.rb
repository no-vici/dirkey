class Dirkey < Formula
  desc "A minimal, keyboard-first terminal file manager for Linux and macOS"
  homepage "https://github.com/no-vici/dirkey"
  url "https://github.com/no-vici/dirkey/archive/refs/tags/v0.2.1.tar.gz"
  sha256 "dd3689c7d86b0442989088372de12cfb37def7e29b61ecb1da42711bdb75e59f"
  license "Apache-2.0"
  head "https://github.com/no-vici/dirkey.git", branch: "main"

  depends_on "rust" => :build

  def install
    system "cargo", "install", *std_cargo_args
  end

  test do
    assert_match "dirkey", shell_output("#{bin}/dirkey --version")
  end
end
