#!/bin/sh
# Stops a push to main that contains fixup commits. pre-commit sets the variables.

[ "$PRE_COMMIT_REMOTE_BRANCH" = refs/heads/main ] || exit 0

commits=$(git log --format='%h %s' "$PRE_COMMIT_FROM_REF..$PRE_COMMIT_TO_REF") || exit 1
fixups=$(printf '%s\n' "$commits" | grep -E '^[0-9a-f]+ (fixup|squash|amend)! ')
[ -z "$fixups" ] && exit 0

echo "These commits must not go to main:"
echo "$fixups"
echo "To squash them, run: GIT_SEQUENCE_EDITOR=true git rebase -i --autosquash origin/main"
exit 1
