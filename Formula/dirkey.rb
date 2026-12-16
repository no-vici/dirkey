class Dirkey < Formula
  desc "A minimal, keyboard-first terminal file manager for Linux and macOS"
  homepage "https://github.com/no-vici/dirkey"
  url "https://github.com/no-vici/dirkey/archive/refs/tags/v0.2.1.tar.gz"
  sha256 "c5673f8078395720cd6c593b70f7dabd1093b9823ba52332b8797bda0f7b6e29"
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
