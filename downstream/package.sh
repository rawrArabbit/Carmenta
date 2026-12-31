#!/usr/bin/env bash
set -euo pipefail
out=${1:?artifact directory required}
mkdir -p "$out"
out=$(realpath "$out")
top=$(mktemp -d)
trap 'rm -rf -- "$top"' EXIT
mkdir -p "$top"/{BUILD,BUILDROOT,RPMS,SOURCES,SPECS,SRPMS}
# Package the exact tested commit, never a moving upstream tarball.
git archive --prefix=carmenta-main/ HEAD | tar -x -C "$top"
(
cd "$top/carmenta-main"
if [[ ! -f Cargo.lock ]]; then cargo generate-lockfile; fi
)
tar -czf "$top/SOURCES/main.tar.gz" -C "$top" carmenta-main
python3 - "$top" "${GITHUB_RUN_NUMBER:?}" "${GITHUB_RUN_ATTEMPT:?}" <<'PY'
import pathlib,re,sys,tomllib
top=pathlib.Path(sys.argv[1]); run,attempt=sys.argv[2:]
if not (run.isdecimal() and attempt.isdecimal()): raise SystemExit('Invalid build number')
source=top/'carmenta-main'
spec=(source/'carmenta.spec').read_text()
version=tomllib.loads((source/'Cargo.toml').read_text())['package']['version']
if not re.search(r'^Version:\s*'+re.escape(version)+r'\s*$',spec,re.M):
    raise SystemExit('Cargo and RPM versions differ; review required')
def replace(pattern,replacement):
    global spec
    spec,n=re.subn(pattern,replacement,spec,flags=re.M)
    if n!=1: raise SystemExit('Unexpected upstream spec layout: '+pattern)
replace(r'^Source0:\s*.*$', 'Source0:        main.tar.gz')
replace(r'^Release:\s*([0-9]+)%\{\?dist\}\s*$',lambda m:f'Release:        {m[1]}.downstream.{run}.{attempt}%{{?dist}}')
replace(r'^cargo build --release\s*$', 'cargo build --release --locked')
replace(r'^%check\s*$', '%check\ncargo test --release --locked --all-targets')
(top/'SPECS/carmenta.spec').write_text(spec)
PY
rpmbuild -ba --define "_topdir $top" "$top/SPECS/carmenta.spec"
mapfile -t srpms < <(find "$top/SRPMS" -maxdepth 1 -type f -name 'carmenta-*.src.rpm' -print)
[[ "${#srpms[@]}" == 1 ]]
cp -- "${srpms[0]}" "$out/"
# Verify the RPM really contains the expected executable and desktop entry.
mapfile -t rpms < <(find "$top/RPMS" -type f -name 'carmenta-[0-9]*.rpm' -print)
[[ "${#rpms[@]}" == 1 ]]
rpm -qpl "${rpms[0]}" | grep -Fx /usr/bin/carmenta
rpm -qpl "${rpms[0]}" | grep -Fx /usr/share/applications/io.github.szymonwilczek.carmenta.desktop
cp -- "${rpms[0]}" "$out/"
(cd "$out"; sha256sum -- *.rpm > SHA256SUMS)
