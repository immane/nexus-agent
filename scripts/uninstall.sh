#!/bin/sh
set -eu

if [ -t 1 ]; then
    printf '\033[38;2;57;255;136m%s\033[0m%s\n' \
        '██    ' '    ████████     ██      ██   ████████' \
        '  ██  ' '    ██      ██     ██  ██           ██' \
        '    ██' '    ██      ██       ██       ████████' \
        '  ██  ' '    ██      ██     ██  ██     ██    ██' \
        '██    ' '    ██      ██   ██      ██   ████████'
    printf '\n'
fi

destination=${1:-"${HOME:?HOME must be set}/.local/bin"}
if [ "$#" -gt 1 ]; then
    printf 'Usage: %s [install-directory]\n' "$0" >&2
    exit 2
fi
case "$destination" in /*) ;; *) destination="./$destination" ;; esac
if [ -d "$destination" ]; then
    destination=$(CDPATH= cd -P -- "$destination" && pwd -P)
    prefix=${destination%/*}
else
    prefix=$(CDPATH= cd -P -- "$(dirname -- "$destination")" && pwd -P) || exit 1
fi
private="$prefix/libexec/nxa"
if [ -L "$prefix/libexec" ] || [ -L "$private" ]; then
    printf 'Refusing symbolic-link directory: %s\n' "$private" >&2
    exit 1
fi

printf 'Remove %s/nxa and its private programs in %s?\n' "$destination" "$private"
printf 'Configuration and credentials will not be removed. [y/N] '
IFS= read -r answer || exit 1
case "$answer" in
    y|Y|yes|YES) ;;
    *) printf 'Cancelled.\n'; exit 0 ;;
esac

for path in "$destination/nxa" \
    "$private/nxa-tui" "$private/nxa-server" "$private/nxa-headless" "$private/nxa-config"; do
    if [ -f "$path" ] || [ -L "$path" ]; then
        rm -- "$path"
        printf 'Removed %s\n' "$path"
    fi
done
rmdir "$private" 2>/dev/null || :
printf 'Uninstall complete. Configuration and credentials were retained.\n'
