#!/bin/sh
# Writes the manifests of a release for Homebrew, Scoop, the AUR and winget from its checksums.
#
# Usage: packaging/manifests.sh 0.2.0 SHA256SUMS

set -eu

version=$1
sums=$2
cd "$(dirname "$0")/.."
mkdir -p Formula bucket packaging/aur packaging/winget

sum() {
    awk -v file="$1" '$2 == file { print $1; found = 1 } END { exit !found }' "$sums" ||
        { echo "no checksum for $1" >&2; exit 1; }
}

mac_arm=$(sum qtask-aarch64-apple-darwin.tar.gz)
mac_intel=$(sum qtask-x86_64-apple-darwin.tar.gz)
linux_arm=$(sum qtask-aarch64-unknown-linux-musl.tar.gz)
linux_intel=$(sum qtask-x86_64-unknown-linux-musl.tar.gz)
windows=$(sum qtask-x86_64-pc-windows-msvc.zip)
arch_arm=$(sum qtask-aarch64.pkg.tar.zst)
arch_intel=$(sum qtask-x86_64.pkg.tar.zst)
download=https://github.com/leofdezzz/qtask/releases/download/v$version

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

cat > packaging/aur/PKGBUILD <<END
# Maintainer: leofdezzz <https://github.com/leofdezzz>
# Written by packaging/manifests.sh of https://github.com/leofdezzz/qtask with each release.
pkgname=qtask-bin
pkgver=$version
pkgrel=1
pkgdesc="Tasks, focus and your PC's health on the screen next to you"
arch=('x86_64' 'aarch64')
url='https://github.com/leofdezzz/qtask'
license=('MIT' 'OFL-1.1')
optdepends=('libnotify: notifications of tasks and focus'
            'xdg-utils: open the page in the browser')
provides=('qtask')
conflicts=('qtask')
options=('!strip' '!debug')
source_x86_64=("qtask-\$pkgver-x86_64.pkg.tar.zst::\$url/releases/download/v\$pkgver/qtask-x86_64.pkg.tar.zst")
source_aarch64=("qtask-\$pkgver-aarch64.pkg.tar.zst::\$url/releases/download/v\$pkgver/qtask-aarch64.pkg.tar.zst")
sha256sums_x86_64=('$arch_intel')
sha256sums_aarch64=('$arch_arm')

package() {
    cp -r --preserve=mode usr "\$pkgdir/"
    mv "\$pkgdir/usr/share/licenses/qtask" "\$pkgdir/usr/share/licenses/\$pkgname"
}
END

{
    cat <<END
pkgbase = qtask-bin
	pkgdesc = Tasks, focus and your PC's health on the screen next to you
	pkgver = $version
	pkgrel = 1
	url = https://github.com/leofdezzz/qtask
	arch = x86_64
	arch = aarch64
	license = MIT
	license = OFL-1.1
	optdepends = libnotify: notifications of tasks and focus
	optdepends = xdg-utils: open the page in the browser
	provides = qtask
	conflicts = qtask
	options = !strip
	options = !debug
	source_x86_64 = qtask-$version-x86_64.pkg.tar.zst::$download/qtask-x86_64.pkg.tar.zst
	sha256sums_x86_64 = $arch_intel
	source_aarch64 = qtask-$version-aarch64.pkg.tar.zst::$download/qtask-aarch64.pkg.tar.zst
	sha256sums_aarch64 = $arch_arm

pkgname = qtask-bin
END
} > packaging/aur/.SRCINFO

schema=1.28.0
winget() { # winget TYPE FILE: the lines that every manifest shares go around the input.
    {
        echo "# yaml-language-server: \$schema=https://aka.ms/winget-manifest.$1.$schema.schema.json"
        echo
        echo "PackageIdentifier: leofdezzz.qtask"
        echo "PackageVersion: $version"
        cat
        echo "ManifestType: $1"
        echo "ManifestVersion: $schema"
    } > "packaging/winget/$2"
}

winget version leofdezzz.qtask.yaml <<END
DefaultLocale: en-US
END

winget installer leofdezzz.qtask.installer.yaml <<END
InstallerType: zip
NestedInstallerType: portable
NestedInstallerFiles:
- RelativeFilePath: qtask-x86_64-pc-windows-msvc\\qtask.exe
  PortableCommandAlias: qtask
Installers:
- Architecture: x64
  InstallerUrl: $download/qtask-x86_64-pc-windows-msvc.zip
  InstallerSha256: $(echo "$windows" | tr a-f A-F)
END

winget defaultLocale leofdezzz.qtask.locale.en-US.yaml <<END
PackageLocale: en-US
Publisher: leofdezzz
PublisherUrl: https://github.com/leofdezzz
PublisherSupportUrl: https://github.com/leofdezzz/qtask/issues
PackageName: qtask
PackageUrl: https://leofdezzz.github.io/qtask/
License: MIT
LicenseUrl: https://github.com/leofdezzz/qtask/blob/main/LICENSE
ShortDescription: Tasks, focus and your PC's health on the screen next to you
Description: A task manager for the terminal with a second-screen panel, a web page and a system monitor.
Moniker: qtask
Tags:
- cli
- dashboard
- system-monitor
- task-manager
- terminal
- todo
- tui
ReleaseNotesUrl: https://github.com/leofdezzz/qtask/releases/tag/v$version
END
