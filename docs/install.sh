#!/bin/sh
# Installs the latest qtask in ~/.local/bin, without root:
#
#   curl -fsSL https://leofdezzz.github.io/qtask/install.sh | sh
#
# QTASK_INSTALL_DIR changes the folder, and QTASK_VERSION picks a version, such as v0.2.0.

set -eu

releases=https://github.com/leofdezzz/qtask/releases

fail() {
    printf 'error: %s\n' "$1" >&2
    exit 1
}

sha256() {
    if command -v sha256sum >/dev/null; then
        sha256sum "$1"
    else
        shasum -a 256 "$1"
    fi | cut -d ' ' -f 1
}

# In a function, so that half a download does nothing.
main() {
    dir=${QTASK_INSTALL_DIR:-$HOME/.local/bin}
    if [ -n "${QTASK_VERSION:-}" ]; then
        url=$releases/download/$QTASK_VERSION
    else
        url=$releases/latest/download
    fi

    arch=$(uname -m)
    case $(uname -s) in
        Linux) system=unknown-linux-musl ;;
        Darwin)
            system=apple-darwin
            # A terminal running under Rosetta says x86_64.
            if [ "$(sysctl -n hw.optional.arm64 2>/dev/null)" = 1 ]; then
                arch=arm64
            fi
            ;;
        *) fail "there is no binary for $(uname -s); on Windows use the PowerShell installer" ;;
    esac
    case $arch in
        x86_64 | amd64) arch=x86_64 ;;
        arm64 | aarch64) arch=aarch64 ;;
        *) fail "there is no binary for $arch; build it with: cargo install --locked --git https://github.com/leofdezzz/qtask" ;;
    esac
    name=qtask-$arch-$system

    temp=$(mktemp -d)
    trap 'rm -rf "$temp"' EXIT
    printf 'Downloading %s\n' "$name"
    curl -fsSL "$url/$name.tar.gz" -o "$temp/$name.tar.gz" || fail "cannot download $url/$name.tar.gz"
    curl -fsSL "$url/SHA256SUMS" -o "$temp/SHA256SUMS" || fail "cannot download $url/SHA256SUMS"
    expected=$(awk -v file="$name.tar.gz" '$2 == file { print $1 }' "$temp/SHA256SUMS")
    if [ -z "$expected" ] || [ "$(sha256 "$temp/$name.tar.gz")" != "$expected" ]; then
        fail "the download is damaged: its checksum does not match"
    fi

    tar -xzf "$temp/$name.tar.gz" -C "$temp"
    mkdir -p "$dir"
    # Copied next to its place first, so that a running qtask can be replaced.
    cp "$temp/$name/qtask" "$dir/.qtask.new"
    chmod 755 "$dir/.qtask.new"
    mv -f "$dir/.qtask.new" "$dir/qtask"
    printf 'Installed %s in %s\n' "$("$dir/qtask" --version)" "$dir"

    case :$PATH: in
        *":$dir:"*) ;;
        *)
            printf '\nThat folder is not in your PATH. Add it with:\n'
            # shellcheck disable=SC2016 # The shell that reads the file expands it.
            case ${SHELL##*/} in
                fish) printf '  fish_add_path %s\n' "$dir" ;;
                zsh) printf '  echo '\''export PATH="%s:$PATH"'\'' >> ~/.zshrc\n' "$dir" ;;
                *) printf '  echo '\''export PATH="%s:$PATH"'\'' >> ~/.bashrc\n' "$dir" ;;
            esac
            printf 'and open a new terminal.\n'
            ;;
    esac
    printf '\nTry: qtask add Call the bank friday at 16:00\n'
    printf '     qtask panel\n'
}

main
