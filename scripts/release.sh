#!/usr/bin/env bash
# Releases an app (see docs/releasing.md): a commit that drops -dev and dates the
# changelog, tagged <app>/vYYYY.N.P, then a commit starting the next -dev version.
# Nothing is pushed without --push.
#
#   scripts/release.sh server               release what's being worked on
#   scripts/release.sh server --push        and push it, so CI builds a draft
#   scripts/release.sh server --patch 2026.2
#                                           start release/server/2026.2 from
#                                           server/v2026.2.0, for patches
#
# On a release/<app>/YYYY.N branch it releases the patch being worked on;
# anywhere else, this year's next release: 2026.3.0 after 2026.2.0, or 2027.1.0
# as the first of a new year.
set -euo pipefail

usage="usage: scripts/release.sh server|android|apple|tizen|webos [--push | --patch YYYY.N]"
app=${1:?$usage}
root=$(git rev-parse --show-toplevel)
cd "$root"

case $app in
server)
    changelog=CHANGELOG.md
    ;;
android | apple | tizen | webos)
    changelog=players/$app/CHANGELOG.md
    ;;
*)
    echo "$usage" >&2
    exit 1
    ;;
esac

push=
case ${2:-} in
'')
    ;;
--push)
    push=1
    ;;
--patch)
    line=${3:?$usage}
    ;;
*)
    echo "$usage" >&2
    exit 1
    ;;
esac

if ! git diff --quiet HEAD; then
    echo "release: commit or stash your changes first" >&2
    exit 1
fi

# Adds an "(unreleased)" section for a version above the newest one.
start_section() {
    sed -i "0,/^## / s//## $1 (unreleased)\n\n## /" "$changelog"
}

if [[ ${2:-} == --patch ]]; then
    git switch -c "release/$app/$line" "$app/v$line.0"
    scripts/set-version.sh "$app" "$line.1-dev"
    start_section "$line.1"
    git commit -qam "Start $app $line.1-dev"
    echo "On release/$app/$line. Cherry-pick fixes from main with git cherry-pick -x."
    exit 0
fi

current=$(scripts/set-version.sh "$app")
branch=$(git branch --show-current)
if [[ $push ]]; then
    # Before anything is committed: a push that's refused would leave a release
    # to undo. The tags also say which version is next.
    git fetch -q --tags origin
    if git rev-parse -q --verify "refs/remotes/origin/$branch" >/dev/null &&
        ! git merge-base --is-ancestor "origin/$branch" HEAD; then
        echo "release: origin/$branch has commits you don't; pull them first" >&2
        exit 1
    fi
fi
if [[ $branch == release/$app/* ]]; then
    release=${current%-dev}
    IFS=. read -r year minor patch <<<"$release"
    next=$year.$minor.$((patch + 1))-dev
elif [[ $branch != main ]]; then
    echo "release: switch to main or a release/$app/* branch first (on ${branch:-no branch})" >&2
    exit 1
else
    year=$(date +%Y)
    last=$(git tag -l "$app/v$year.*" | sed "s|^$app/v$year\.\([0-9]*\)\..*|\1|" | sort -n | tail -1)
    minor=$((${last:-0} + 1))
    release=$year.$minor.0
    next=$year.$((minor + 1)).0-dev
fi

if git rev-parse -q --verify "refs/tags/$app/v$release" >/dev/null; then
    echo "release: $app/v$release is tagged already" >&2
    exit 1
fi
if ! grep -q '^## .* (unreleased)$' "$changelog"; then
    echo "release: $changelog has no \"(unreleased)\" section" >&2
    exit 1
fi
# The section becomes the GitHub release's notes, and CI refuses an empty one.
if ! awk '/^## / { if (found) { exit } if (/ \(unreleased\)$/) { found = 1; next } } found' "$changelog" |
    grep '[^[:space:]]' >/dev/null; then
    echo "release: the \"(unreleased)\" section in $changelog is empty; say what changed first" >&2
    exit 1
fi

scripts/set-version.sh "$app" "$release"
# The heading said what main was working toward; the release may be a new year's.
sed -i "0,/^## .* (unreleased)$/ s//## $release ($(date +%F))/" "$changelog"
git commit -qam "Release $app $release"
git tag -a "$app/v$release" -m "Media Cabinet $app $release"

scripts/set-version.sh "$app" "$next"
start_section "${next%-dev}"
git commit -qam "Start $app $next"

# Both or neither, so a tag never goes out without its branch.
publish=(git push --atomic origin "$branch" "$app/v$release")
if [[ ! $push ]]; then
    echo "Tagged $app/v$release. Push with: ${publish[*]}"
elif "${publish[@]}"; then
    echo "Pushed $app/v$release. Publish the draft release once CI has made it."
else
    echo "release: $app/v$release is tagged but not pushed. Try again with: ${publish[*]}" >&2
    exit 1
fi
