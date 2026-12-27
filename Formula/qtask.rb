# Written by packaging/manifests.sh with each release.
class Qtask < Formula
  desc "Tasks, focus and your PC's health on the screen next to you"
  homepage "https://github.com/leofdezzz/qtask"
  version "0.2.0"
  license "MIT"

  on_macos do
    on_arm do
      url "https://github.com/leofdezzz/qtask/releases/download/v0.2.0/qtask-aarch64-apple-darwin.tar.gz"
      sha256 "834bcf2c78e39ed6244b5e2378941d292e1e3a00e62fb1fe0caebe3073e84e3e"
    end
    on_intel do
      url "https://github.com/leofdezzz/qtask/releases/download/v0.2.0/qtask-x86_64-apple-darwin.tar.gz"
      sha256 "8ff22d68897465cf7a7d4f65ed087ccb7ccfc90a5d88a584c640edb89880e1f3"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/leofdezzz/qtask/releases/download/v0.2.0/qtask-aarch64-unknown-linux-musl.tar.gz"
      sha256 "ccede9a4e072333701d6eaf66b23f1f5df62cf63d31d936588ac6d828e48027b"
    end
    on_intel do
      url "https://github.com/leofdezzz/qtask/releases/download/v0.2.0/qtask-x86_64-unknown-linux-musl.tar.gz"
      sha256 "2823685dab485467af590ded1c396dd060cce118c5144d9fc7fa6675f6290e87"
    end
  end

  def install
    bin.install "qtask"
    generate_completions_from_executable(bin/"qtask", "completions")
  end

  test do
    ENV["QTASK_DB"] = testpath/"qtask.db"
    system bin/"qtask", "add", "Buy bread"
    assert_match "Buy bread", shell_output("#{bin}/qtask list")
  end
end
