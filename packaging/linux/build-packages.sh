#!/usr/bin/env bash
# Builds Linux release packages from an already-built target/release/mestlauch:
#   - .deb (Debian/Ubuntu)
#   - .rpm (Fedora/RHEL/openSUSE)
#   - .AppImage (portable, any x86_64 distro with FUSE or --appimage-extract-and-run)
#   - .tar.gz (portable archive without an installer)
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"

VERSION="${VERSION:-$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1)}"
if [ -z "$VERSION" ]; then
  echo "build-packages: could not determine version" >&2
  exit 1
fi
DEB_ARCH="amd64"
RPM_ARCH="x86_64"
OUT="${OUT:-dist}"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

if [ -z "${BIN:-}" ]; then
  if [ -x "target/release/mestlaunch" ]; then
    BIN="target/release/mestlaunch"
  else
    BIN="$(find target -maxdepth 3 -type f -name mestlaunch -perm -u+x 2>/dev/null | head -n1 || true)"
  fi
fi
if [ -z "${BIN:-}" ] || [ ! -x "$BIN" ]; then
  echo "build-packages: release binary not found (cwd=$(pwd))" >&2
  ls -la target 2>&1 | head -20 >&2 || true
  ls -la target/release 2>&1 | head -40 >&2 || true
  exit 1
fi
echo "build-packages: packaging $VERSION from $BIN"

mkdir -p "$OUT" "$WORK/root"
install -Dm755 "$BIN" "$WORK/root/usr/bin/mestlauch"
install -Dm644 packaging/linux/mestlauch.desktop "$WORK/root/usr/share/applications/mestlauch.desktop"
install -Dm644 assets/icon.png "$WORK/root/usr/share/icons/hicolor/256x256/apps/mestlauch.png"
strip "$WORK/root/usr/bin/mestlauch" 2>/dev/null || true

# --- .deb -------------------------------------------------------------------
DEB="$WORK/deb"
cp -a "$WORK/root" "$DEB"
mkdir -p "$DEB/DEBIAN"
INSTALLED_SIZE="$(du -sk "$DEB/usr" | cut -f1)"
cat > "$DEB/DEBIAN/control" <<EOF
Package: mestlauch
Version: $VERSION
Section: utils
Priority: optional
Architecture: $DEB_ARCH
Maintainer: Alejandro Perez Acosta <ardevdts@gmail.com>
Installed-Size: $INSTALLED_SIZE
Depends: libc6 (>= 2.35), libgcc-s1, libxkbcommon0
Description: Keyboard-first desktop launcher built with Rune
 Mestlauch is a keyboard-first desktop launcher for applications,
 commands, calculator, clipboard history, web search, and files.
EOF
chmod 0644 "$DEB/DEBIAN/control"
dpkg-deb --root-owner-group --build "$DEB" "$OUT/mestlauch_${VERSION}_${DEB_ARCH}.deb" >/dev/null

# --- .rpm -------------------------------------------------------------------
RPMROOT="$WORK/rpm"
mkdir -p "$RPMROOT"/{BUILD,RPMS,SOURCES,SPECS,SRPMS}
cat > "$RPMROOT/SPECS/mestlauch.spec" <<EOF
Name: mestlauch
Version: $VERSION
Release: 1
Summary: Keyboard-first desktop launcher built with Rune
License: Proprietary
URL: https://github.com/ardevdevts/mestlaunch
BuildArch: $RPM_ARCH
AutoReqProv: no
Requires: glibc >= 2.35, libxkbcommon

%description
Mestlauch is a keyboard-first desktop launcher for applications,
commands, calculator, clipboard history, web search, and files.

%install
mkdir -p %{buildroot}/usr
cp -a "$WORK/root/." %{buildroot}/

%files
/usr/bin/mestlauch
/usr/share/applications/mestlauch.desktop
/usr/share/icons/hicolor/256x256/apps/mestlauch.png
EOF
rpmbuild -bb --define "_topdir $RPMROOT" "$RPMROOT/SPECS/mestlauch.spec" >/dev/null
cp "$RPMROOT/RPMS/$RPM_ARCH/mestlauch-${VERSION}-1.${RPM_ARCH}.rpm" "$OUT/"

# --- .AppImage --------------------------------------------------------------
APPDIR="$WORK/AppDir"
mkdir -p "$APPDIR/usr"
cp -a "$WORK/root/usr/." "$APPDIR/usr/"
cp packaging/linux/mestlauch.desktop "$APPDIR/mestlauch.desktop"
cp assets/icon.png "$APPDIR/mestlauch.png"
cp assets/icon.png "$APPDIR/.DirIcon"
cat > "$APPDIR/AppRun" <<'EOF'
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
exec "$HERE/usr/bin/mestlauch" "$@"
EOF
chmod +x "$APPDIR/AppRun"
APPIMAGETOOL="${APPIMAGETOOL:-$WORK/appimagetool-x86_64.AppImage}"
if [ ! -x "$APPIMAGETOOL" ]; then
  curl -fsSL -o "$APPIMAGETOOL" \
    "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage"
  chmod +x "$APPIMAGETOOL"
fi
ARCH=x86_64 "$APPIMAGETOOL" --appimage-extract-and-run "$APPDIR" \
  "$OUT/mestlauch-${VERSION}-${RPM_ARCH}.AppImage" >/dev/null

# --- portable .tar.gz -------------------------------------------------------
tar -czf "$OUT/mestlauch-${VERSION}-linux-${RPM_ARCH}.tar.gz" -C "$WORK/root" usr

ls -lh "$OUT"
