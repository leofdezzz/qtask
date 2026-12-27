# Written by packaging/manifests.sh with each release.
class Qtask < Formula
  desc "Tasks, focus and your PC's health on the screen next to you"
  homepage "https://github.com/leofdezzz/qtask"
  version "0.2.1"
  license "MIT"

  on_macos do
    on_arm do
      url "https://github.com/leofdezzz/qtask/releases/download/v0.2.1/qtask-aarch64-apple-darwin.tar.gz"
      sha256 "63881a9e8a179f3e0faab444fcee6c7ebf9120c37c1fdf2b21bff696c677ca2d"
    end
    on_intel do
      url "https://github.com/leofdezzz/qtask/releases/download/v0.2.1/qtask-x86_64-apple-darwin.tar.gz"
      sha256 "49bd6fa9a264e82ab00280a290b1fe35eb80633b50b4334156572bea11093b8c"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/leofdezzz/qtask/releases/download/v0.2.1/qtask-aarch64-unknown-linux-musl.tar.gz"
      sha256 "ffdb59d3802bc1dd68285b9cd495f485b113c4ca9949f804f3d0b8c79d5ee586"
    end
    on_intel do
      url "https://github.com/leofdezzz/qtask/releases/download/v0.2.1/qtask-x86_64-unknown-linux-musl.tar.gz"
      sha256 "e6b819c0b3a9ca458f552bbf133cf8b747fb39e80c4370960b439f702e018bef"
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
