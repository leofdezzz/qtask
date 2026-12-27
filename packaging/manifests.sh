#!/bin/sh
# Writes the Homebrew formula and the Scoop manifest of a release from its checksums.
#
# Usage: packaging/manifests.sh 0.2.0 SHA256SUMS

set -eu

version=$1
sums=$2
cd "$(dirname "$0")/.."
mkdir -p Formula bucket

sum() {
    awk -v file="$1" '$2 == file { print $1; found = 1 } END { exit !found }' "$sums" ||
        { echo "no checksum for $1" >&2; exit 1; }
}

mac_arm=$(sum qtask-aarch64-apple-darwin.tar.gz)
mac_intel=$(sum qtask-x86_64-apple-darwin.tar.gz)
linux_arm=$(sum qtask-aarch64-unknown-linux-musl.tar.gz)
linux_intel=$(sum qtask-x86_64-unknown-linux-musl.tar.gz)
windows=$(sum qtask-x86_64-pc-windows-msvc.zip)

cat > Formula/qtask.rb <<END
# Written by packaging/manifests.sh with each release.
class Qtask < Formula
  desc "Tasks, focus and your PC's health on the screen next to you"
  homepage "https://github.com/leofdezzz/qtask"
  version "$version"
  license "MIT"

  on_macos do
    on_arm do
      url "https://github.com/leofdezzz/qtask/releases/download/v$version/qtask-aarch64-apple-darwin.tar.gz"
      sha256 "$mac_arm"
    end
    on_intel do
      url "https://github.com/leofdezzz/qtask/releases/download/v$version/qtask-x86_64-apple-darwin.tar.gz"
      sha256 "$mac_intel"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/leofdezzz/qtask/releases/download/v$version/qtask-aarch64-unknown-linux-musl.tar.gz"
      sha256 "$linux_arm"
    end
    on_intel do
      url "https://github.com/leofdezzz/qtask/releases/download/v$version/qtask-x86_64-unknown-linux-musl.tar.gz"
      sha256 "$linux_intel"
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
END

cat > bucket/qtask.json <<END
{
    "version": "$version",
    "description": "Tasks, focus and your PC's health on the screen next to you",
    "homepage": "https://github.com/leofdezzz/qtask",
    "license": "MIT",
    "architecture": {
        "64bit": {
            "url": "https://github.com/leofdezzz/qtask/releases/download/v$version/qtask-x86_64-pc-windows-msvc.zip",
            "hash": "$windows",
            "extract_dir": "qtask-x86_64-pc-windows-msvc"
        }
    },
    "bin": "qtask.exe",
    "checkver": "github",
    "autoupdate": {
        "architecture": {
            "64bit": {
                "url": "https://github.com/leofdezzz/qtask/releases/download/v\$version/qtask-x86_64-pc-windows-msvc.zip"
            }
        }
    }
}
END
