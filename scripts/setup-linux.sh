#!/usr/bin/env bash
set -euo pipefail

AUTO_YES=0
INCLUDE_OPTIONAL=1

usage() {
  cat <<'EOF'
Usage: ./scripts/setup-linux.sh [OPTIONS]

Checks and installs Linux build/runtime dependencies for Lora Music Player (Tauri v2 / Rust).
Supports Arch (pacman), Debian/Ubuntu (apt), and Fedora (dnf).

Options:
  -y, --yes          Install missing packages without prompting
      --no-optional  Skip optional runtime tools (yt-dlp, ffmpeg)
  -h, --help         Show this help message
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    -y|--yes)
      AUTO_YES=1
      shift
      ;;
    --no-optional)
      INCLUDE_OPTIONAL=0
      shift
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "Unknown option: $1" >&2
      usage >&2
      exit 1
      ;;
  esac
done

PKG_MGR=""
DISTRO_LABEL=""
REQUIRED_PKGS=()
OPTIONAL_PKGS=()

if command -v pacman >/dev/null 2>&1; then
  PKG_MGR="pacman"
  DISTRO_LABEL="Arch Linux / pacman"
  REQUIRED_PKGS=(
    webkit2gtk-4.1
    libayatana-appindicator
    gtk3
    librsvg
    base-devel
    curl
    wget
    file
    openssl
    pkgconf
    alsa-lib
    dbus
    patchelf
    gst-plugins-good
    gst-plugins-bad
    gst-libav
    gst-plugin-pipewire
  )
  OPTIONAL_PKGS=(yt-dlp ffmpeg)
elif command -v apt-get >/dev/null 2>&1; then
  PKG_MGR="apt"
  DISTRO_LABEL="Debian / Ubuntu (apt)"
  REQUIRED_PKGS=(
    libwebkit2gtk-4.1-dev
    libayatana-appindicator3-dev
    librsvg2-dev
    patchelf
    libasound2-dev
    libdbus-1-dev
    libssl-dev
    libxdo-dev
    pkg-config
    build-essential
    curl
    wget
    file
    gstreamer1.0-plugins-good
    gstreamer1.0-plugins-bad
    gstreamer1.0-libav
  )
  OPTIONAL_PKGS=(yt-dlp ffmpeg)
elif command -v dnf >/dev/null 2>&1; then
  PKG_MGR="dnf"
  DISTRO_LABEL="Fedora (dnf)"
  REQUIRED_PKGS=(
    webkit2gtk4.1-devel
    libappindicator-gtk3-devel
    librsvg2-devel
    patchelf
    alsa-lib-devel
    dbus-devel
    openssl-devel
    libxdo-devel
    pkgconf-pkg-config
    gcc
    gcc-c++
    make
    curl
    wget
    file
    gstreamer1-plugins-good
    gstreamer1-plugins-bad-free
    pipewire-gstreamer
  )
  OPTIONAL_PKGS=(yt-dlp ffmpeg-free)
else
  echo "Unsupported package manager. Install WebKitGTK 4.1, ayatana-appindicator3, librsvg2, DBus, ALSA, OpenSSL, patchelf, and pkg-config manually." >&2
  exit 1
fi

is_installed() {
  local pkg="$1"
  case "$PKG_MGR" in
    pacman)
      pacman -Qi "$pkg" >/dev/null 2>&1 || pacman -Qg "$pkg" >/dev/null 2>&1
      ;;
    apt)
      dpkg-query -W -f='${Status}' "$pkg" 2>/dev/null | grep -q "install ok installed"
      ;;
    dnf)
      rpm -q "$pkg" >/dev/null 2>&1
      ;;
  esac
}

MISSING_REQUIRED=()
for pkg in "${REQUIRED_PKGS[@]}"; do
  if ! is_installed "$pkg"; then
    MISSING_REQUIRED+=("$pkg")
  fi
done

MISSING_OPTIONAL=()
if [[ "$INCLUDE_OPTIONAL" -eq 1 ]]; then
  for pkg in "${OPTIONAL_PKGS[@]}"; do
    if ! is_installed "$pkg"; then
      MISSING_OPTIONAL+=("$pkg")
    fi
  done
fi

echo "Detected: ${DISTRO_LABEL}"
echo ""

if [[ ${#MISSING_REQUIRED[@]} -eq 0 ]]; then
  echo "Required Tauri v2 dependencies: all installed."
else
  echo "Missing required packages (${#MISSING_REQUIRED[@]}):"
  printf '  - %s\n' "${MISSING_REQUIRED[@]}"
fi

if [[ "$INCLUDE_OPTIONAL" -eq 1 ]]; then
  if [[ ${#MISSING_OPTIONAL[@]} -eq 0 ]]; then
    echo "Optional tools (yt-dlp, ffmpeg): all installed."
  else
    echo "Missing optional packages (${#MISSING_OPTIONAL[@]}):"
    printf '  - %s\n' "${MISSING_OPTIONAL[@]}"
    if [[ "$PKG_MGR" == "apt" ]]; then
      echo "Note: distro yt-dlp on Debian/Ubuntu can be older; Lora Settings can also download the standalone yt-dlp binary."
    fi
  fi
fi

TO_INSTALL=()
if [[ ${#MISSING_REQUIRED[@]} -gt 0 ]]; then
  TO_INSTALL+=("${MISSING_REQUIRED[@]}")
fi
if [[ ${#MISSING_OPTIONAL[@]} -gt 0 ]]; then
  TO_INSTALL+=("${MISSING_OPTIONAL[@]}")
fi

if [[ ${#TO_INSTALL[@]} -gt 0 ]]; then
  echo ""
  case "$PKG_MGR" in
    pacman)
      INSTALL_CMD=(sudo pacman -S --needed "${TO_INSTALL[@]}")
      ;;
    apt)
      INSTALL_CMD=(sudo apt-get install -y "${TO_INSTALL[@]}")
      ;;
    dnf)
      INSTALL_CMD=(sudo dnf install -y "${TO_INSTALL[@]}")
      ;;
  esac

  echo "Command to run:"
  if [[ "$PKG_MGR" == "apt" ]]; then
    echo "  sudo apt-get update"
  fi
  echo "  ${INSTALL_CMD[*]}"

  if [[ "$AUTO_YES" -ne 1 ]]; then
    read -r -p "Proceed with installation? [y/N] " reply
    case "$reply" in
      y|Y|yes|YES)
        ;;
      *)
        echo "Aborted. No packages were modified."
        exit 0
        ;;
    esac
  fi

  if [[ "$PKG_MGR" == "apt" ]]; then
    sudo apt-get update
  fi
  "${INSTALL_CMD[@]}"
fi

echo ""
if command -v cargo >/dev/null 2>&1 && command -v rustc >/dev/null 2>&1; then
  echo "Rust toolchain: $(rustc --version)"
else
  echo "Rust toolchain not found. Install rustup from https://rustup.rs before building."
fi

echo "Done."
