class Dirkey < Formula
  desc "A minimal, keyboard-first terminal file manager for Linux and macOS"
  homepage "https://github.com/no-vici/dirkey"
  url "https://github.com/no-vici/dirkey/archive/refs/tags/v0.2.0.tar.gz"
  sha256 "681cf860d31513843135c82f3ae38cf07263ff8912a3c0e2e762972658b3fdb6"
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
