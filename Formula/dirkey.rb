class Dirkey < Formula
  desc "A minimal, keyboard-first terminal file manager for Linux and macOS"
  homepage "https://github.com/no-vici/dirkey"
  url "https://github.com/no-vici/dirkey/archive/refs/tags/v0.2.1.tar.gz"
  sha256 "8d2afff467b05b6f7f4dbcaf91452c5a4509a1a6fcad796012f9a6443034923c"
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
