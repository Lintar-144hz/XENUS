#!/bin/sh
# Staged installation tests for the XENUS Native Installation Manager.
# Never writes to the real /usr or to the invoking user's config.
set -eu

ROOT_DIR=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
INSTALLER=${1:-rust/installer/target/release/xenus-installer}
case "$INSTALLER" in
    /*) ;;
    *) INSTALLER="$ROOT_DIR/$INSTALLER" ;;
esac

if [ ! -x "$INSTALLER" ]; then
    echo "install_test: installer not executable: $INSTALLER" >&2
    exit 2
fi

TMP=$(mktemp -d "${TMPDIR:-/tmp}/xenus-install.XXXXXX")
CHECKS=0
cleanup() { rm -rf "$TMP"; }
trap cleanup EXIT HUP INT TERM

ok() {
    CHECKS=$((CHECKS + 1))
    printf '  PASS: %s\n' "$1"
}

bad() {
    printf '  FAIL: %s\n' "$1" >&2
    exit 1
}

same_file() {
    [ -f "$1" ] || bad "$2 (missing $1)"
    printf '%s\n' "$3" | cmp -s - "$1" || bad "$2 (content changed)"
    ok "$2"
}

do_install() {
    prefix=$1
    dest=$2
    shift 2
    "$INSTALLER" install \
        --source "$ROOT_DIR" \
        --prefix "$prefix" \
        --destdir "$dest" \
        --bindir "$prefix/bin" \
        --libdir "$prefix/lib" \
        --includedir "$prefix/include" \
        --sharedir "$prefix/share/xenus" \
        --no-dev "$@"
}

do_uninstall() {
    prefix=$1
    dest=$2
    shift 2
    "$INSTALLER" uninstall \
        --prefix "$prefix" \
        --destdir "$dest" \
        --bindir "$prefix/bin" \
        --libdir "$prefix/lib" \
        --includedir "$prefix/include" \
        --sharedir "$prefix/share/xenus" "$@"
}

echo "== XENUS staged installation tests =="

HOME="$TMP/home"
export HOME
mkdir -p "$HOME/.config/xenus" "$HOME/.local/share/xenus" "$HOME/.cache/xenus"
printf 'config-sentinel\n' > "$HOME/.config/xenus/config"
printf 'data-sentinel\n' > "$HOME/.local/share/xenus/state"
printf 'cache-sentinel\n' > "$HOME/.cache/xenus/cache"

STAGE="$TMP/stage"
mkdir -p "$STAGE/usr/bin"
ln -s /old/prefix/xenus "$STAGE/usr/bin/xenus"

# --- install / command integration / permissions ---------------------------
do_install /usr "$STAGE" > "$TMP/install.log" 2>&1 ||
    bad "install exits successfully: $(cat "$TMP/install.log")"
[ -f "$STAGE/usr/bin/xenus" ] || bad "xenus is installed at /usr/bin/xenus"
[ ! -L "$STAGE/usr/bin/xenus" ] || bad "reinstall replaces a stale symlink"
ok "xenus is installed at /usr/bin/xenus"

[ "$(stat -c '%a' "$STAGE/usr/bin/xenus")" = 755 ] ||
    bad "xenus mode is 0755"
ok "xenus mode is 0755"

for tool in xenus-bios xfirm xrecovery xenus-installer; do
    [ -x "$STAGE/usr/bin/$tool" ] || bad "$tool is installed and executable"
done
ok "companion commands are installed"

[ -f "$STAGE/usr/share/xenus/config.sample" ] || bad "config sample is installed"
[ "$(stat -c '%a' "$STAGE/usr/share/xenus/config.sample")" = 644 ] ||
    bad "config sample mode is 0644"
ok "default configuration sample is installed with 0644"

[ "$(stat -c '%a' "$STAGE/usr/share/xenus/.install-manifest")" = 644 ] ||
    bad "manifest mode is 0644"
awk -F '	' '$1 == "file" && $2 == "/usr/bin/xenus" && $3 == "0755" { ok = 1 } END { exit !ok }' \
    "$STAGE/usr/share/xenus/.install-manifest" ||
    bad "manifest records /usr/bin/xenus"
ok "checksummed uninstall manifest is installed"

[ -f "$STAGE/usr/share/xenus/docs/RUNNER.md" ] || bad "runner docs are installed"
[ -f "$STAGE/usr/share/xenus/docs/README.md" ] || bad "README is installed"
ok "resources and documentation are installed"

"$STAGE/usr/bin/xenus" -v > "$TMP/version.log" 2>&1 || bad "installed xenus runs"
grep -Eq '^xenus [0-9]' "$TMP/version.log" || bad "installed xenus reports its version"
ok "installed command executes without manual configuration"

same_file "$HOME/.config/xenus/config" "user config was not modified" "config-sentinel"
same_file "$HOME/.local/share/xenus/state" "user data was not modified" "data-sentinel"
same_file "$HOME/.cache/xenus/cache" "user cache was not modified" "cache-sentinel"

# --- reinstall is idempotent and restores integration ----------------------
do_install /usr "$STAGE" > "$TMP/reinstall.log" 2>&1 ||
    bad "reinstall exits successfully"
[ -f "$STAGE/usr/bin/xenus" ] || bad "reinstall restores /usr/bin/xenus"
ok "reinstall restores the command automatically"

"$INSTALLER" status \
    --prefix /usr --destdir "$STAGE" --bindir /usr/bin --libdir /usr/lib \
    --includedir /usr/include --sharedir /usr/share/xenus > "$TMP/status.log" 2>&1 ||
    bad "status reports the installation"
grep -q '^XENUS installed under /usr' "$TMP/status.log" ||
    bad "status names the install prefix"
ok "status reports the managed installation"

# --- safe uninstall keeps modified files, unknown files and user data ------
printf 'locally-modified\n' >> "$STAGE/usr/bin/xenus-bios"
printf 'keep-me\n' > "$STAGE/usr/share/xenus/local-user-file"
do_uninstall /usr "$STAGE" > "$TMP/uninstall.log" 2>&1 ||
    bad "safe uninstall exits successfully"
[ ! -e "$STAGE/usr/bin/xenus" ] || bad "uninstall removes /usr/bin/xenus"
[ -f "$STAGE/usr/bin/xenus-bios" ] || bad "uninstall keeps a modified file"
[ -f "$STAGE/usr/share/xenus/local-user-file" ] || bad "uninstall keeps unknown files"
[ -f "$STAGE/usr/share/xenus/.install-manifest" ] || bad "safe uninstall keeps its manifest"
ok "safe uninstall removes owned files only and keeps a recovery manifest"

same_file "$HOME/.config/xenus/config" "uninstall keeps user config" "config-sentinel"
same_file "$HOME/.local/share/xenus/state" "uninstall keeps user data" "data-sentinel"
same_file "$HOME/.cache/xenus/cache" "uninstall keeps user cache" "cache-sentinel"

# --- forced removal finishes the job without touching unknown files --------
do_uninstall /usr "$STAGE" --force > "$TMP/force.log" 2>&1 ||
    bad "forced uninstall exits successfully"
[ ! -e "$STAGE/usr/bin/xenus-bios" ] || bad "forced uninstall removes modified files"
[ ! -e "$STAGE/usr/share/xenus/.install-manifest" ] || bad "forced uninstall removes the manifest"
[ -f "$STAGE/usr/share/xenus/local-user-file" ] || bad "forced uninstall keeps unknown files"
ok "forced uninstall removes modified owned files only"

if do_uninstall /usr "$STAGE" > "$TMP/uninstall-again.log" 2>&1; then
    bad "uninstall without a manifest must refuse"
fi
ok "uninstall refuses when no manifest exists"

# --- alternate prefix (Ubuntu/Fedora packaging style) ----------------------
STAGE2="$TMP/stage-local"
do_install /usr/local "$STAGE2" > "$TMP/local.log" 2>&1 ||
    bad "install under /usr/local exits successfully"
[ -x "$STAGE2/usr/local/bin/xenus" ] || bad "/usr/local/bin/xenus is installed"
do_uninstall /usr/local "$STAGE2" > "$TMP/local-uninstall.log" 2>&1 ||
    bad "uninstall under /usr/local exits successfully"
[ ! -e "$STAGE2/usr/local/bin/xenus" ] || bad "/usr/local/bin/xenus is removed"
ok "alternate PREFIX layout installs and uninstalls"

printf '== install: %s checks, 0 failure(s) ==\n' "$CHECKS"
