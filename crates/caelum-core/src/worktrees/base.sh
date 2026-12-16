# Shared by local and SSH creation. Only the resolved commit goes to stdout.
worktree_revision() {
    base=$1
    tracking=
    case "$base" in
        main|master)
            remote=$(git config --get "branch.$base.remote" || :)
            if [ -n "$remote" ] && [ "$remote" != . ]; then
                source=$(git config --get "branch.$base.merge" || :)
                source=${source:-refs/heads/$base}
                tracking="refs/remotes/$remote/${source#refs/heads/}"
            elif [ -z "$remote" ] && git show-ref --verify --quiet "refs/remotes/origin/$base"; then
                remote=origin
                source="refs/heads/$base"
                tracking="refs/remotes/origin/$base"
            fi
            ;;
        */*)
            if ! git show-ref --verify --quiet "refs/heads/$base" &&
                git show-ref --verify --quiet "refs/remotes/$base"; then
                remote=${base%%/*}
                source="refs/heads/${base#*/}"
                tracking="refs/remotes/$base"
            fi
            ;;
    esac
    if [ -n "$tracking" ]; then
        git remote get-url -- "$remote" >/dev/null || return 1
        git check-ref-format "$source" || return 1
        # FETCH_HEAD is shared with other fetches; resolve the specific tracking ref.
        git fetch --no-tags --no-write-fetch-head -- "$remote" "+$source:$tracking" >&2 || return 1
        base=$tracking
    fi
    git rev-parse --verify --end-of-options "$base^{commit}"
}
