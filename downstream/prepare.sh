#!/usr/bin/env bash
set -euo pipefail
# Run only in a disposable, full-history checkout.
repo=${UPSTREAM_URL:-https://github.com/szymonwilczek/carmenta.git}
out=${1:?artifact directory required}
mkdir -p "$out"
out=$(realpath "$out")
base=$(git rev-parse HEAD)
git fetch --no-tags "$repo" main
incoming=$(git rev-parse FETCH_HEAD)
common=$(git merge-base "$base" "$incoming")
if git show-ref --verify --quiet refs/remotes/origin/upstream; then
    previous=$(git rev-parse refs/remotes/origin/upstream)
    git merge-base --is-ancestor "$previous" "$incoming" || {
        echo "Upstream history changed; review required." >&2; exit 1;
    }
fi
git switch -c candidate
if ! git merge-base --is-ancestor "$incoming" "$base"; then
    # A change to any downstream-customized path needs human review.
    # Git's native conflict check is a second, independent safeguard.
    python3 - "$common" "$base" "$incoming" <<'PY'
import fnmatch, pathlib, subprocess, sys
common, base, incoming = sys.argv[1:]
def changed(a,b):
    return set(subprocess.check_output(['git','diff','--name-only','-z',a,b]).decode().strip('\0').split('\0')) - {''}
ours=changed(common,base)
theirs=changed(common,incoming)
watch=pathlib.Path('downstream/watch-paths.txt').read_text().splitlines()
watch=[line.strip() for line in watch if line.strip() and not line.lstrip().startswith('#')]
overlap=sorted(theirs & ours | {p for p in theirs if any(fnmatch.fnmatchcase(p, pattern) for pattern in watch)})
if overlap:
    print('Upstream changes overlap downstream customizations:',file=sys.stderr)
    print('\n'.join(overlap),file=sys.stderr)
    sys.exit(1)
PY
    git -c user.name='Carmenta automation' -c user.email='41898282+github-actions[bot]@users.noreply.github.com'         merge --no-ff --no-edit "$incoming"
fi
candidate=$(git rev-parse HEAD)
published=$(git rev-parse --verify refs/remotes/origin/published 2>/dev/null || true)
needed=true
if [[ "$candidate" == "$published" && "${FORCE_BUILD:-false}" != true ]]; then
    needed=false
fi
printf 'base=%s\ncandidate=%s\nupstream=%s\nneeded=%s\n' "$base" "$candidate" "$incoming" "$needed" > "$out/plan"
if [[ "$needed" == true ]]; then
    git bundle create "$out/candidate.bundle" refs/heads/candidate
fi
cat "$out/plan"
