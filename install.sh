#!/bin/sh
# Instalira (ili ažurira) Dvopanel za trenutnog korisnika, bez sudo.
#
#   Sa interneta:   curl -fsSL https://raw.githubusercontent.com/laza80/dvopanel/main/install.sh | sh
#   Iz raspakovanog foldera:   sh install.sh          (sh install.sh --build  = kompajliraj iz koda)
set -e
REPO="laza80/dvopanel"

here=""
case "$0" in
    */install.sh | install.sh) here="$(cd "$(dirname "$0")" && pwd)" ;;
esac

if [ -n "$here" ] && [ -f "$here/dvopanel.desktop" ]; then
    SRC="$here"
    cd "$SRC"
    if [ "${1:-}" = "--build" ] || [ ! -x ./dvopanel ]; then
        if ! command -v cargo >/dev/null 2>&1; then
            echo "Rust nije instaliran: https://rustup.rs"
            exit 1
        fi
        cargo build --release
        BIN="$SRC/target/release/dvopanel"
    else
        BIN="$SRC/dvopanel"
    fi
else
    case "$(uname -m)" in
        x86_64) ;;
        *) echo "Gotov program postoji samo za x86_64. Kompajliraj iz koda: github.com/$REPO"; exit 1 ;;
    esac
    URL="${DVOPANEL_TARBALL:-https://github.com/$REPO/releases/latest/download/dvopanel-x86_64-linux.tar.gz}"
    TMP="$(mktemp -d)"
    trap 'rm -rf "$TMP"' EXIT
    echo "Preuzimam poslednju verziju…"
    if command -v curl >/dev/null 2>&1; then
        curl -fsSL "$URL" | tar xz -C "$TMP"
    elif command -v wget >/dev/null 2>&1; then
        wget -qO- "$URL" | tar xz -C "$TMP"
    else
        echo "Potreban je curl ili wget."
        exit 1
    fi
    SRC="$TMP/dvopanel"
    BIN="$SRC/dvopanel"
fi

mkdir -p "$HOME/.local/bin" "$HOME/.local/share/applications"
for S in 16 32 48 64 128 256; do
    mkdir -p "$HOME/.local/share/icons/hicolor/${S}x${S}/apps"
    install -m 644 "$SRC/assets/dvopanel-$S.png" "$HOME/.local/share/icons/hicolor/${S}x${S}/apps/dvopanel.png"
done
command -v gtk-update-icon-cache >/dev/null 2>&1 && \
    gtk-update-icon-cache -q -t "$HOME/.local/share/icons/hicolor" 2>/dev/null || true

# zamena preko privremenog imena radi i dok je program pokrenut
install -m 755 "$BIN" "$HOME/.local/bin/.dvopanel.new"
mv -f "$HOME/.local/bin/.dvopanel.new" "$HOME/.local/bin/dvopanel"

sed "s|^Exec=.*|Exec=$HOME/.local/bin/dvopanel|" "$SRC/dvopanel.desktop" \
    > "$HOME/.local/share/applications/dvopanel.desktop"
command -v update-desktop-database >/dev/null 2>&1 && \
    update-desktop-database "$HOME/.local/share/applications" 2>/dev/null || true

echo "Gotovo. Dvopanel je u meniju aplikacija, ili ga pokreni komandom: dvopanel"
echo "Nove verzije program sam nudi (dugme u naslovnoj traci)."
command -v pkexec >/dev/null 2>&1 || \
    echo "Savet: 'sudo apt install pkexec' za KDE prozor za lozinku (inače se lozinka unosi u samom programu)."
