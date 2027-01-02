#!/bin/sh
# Inspect the actual executable, including paths in dependencies' panic messages.
set -eu
test -s "$1"
if LC_ALL=C grep -aFq -e "$2/" -e "$3/" -e '/Users/' -e '/Volumes/' -e '/home/' -e ":\\Users\\" "$1"; then
    echo 'Local build path in executable. Do not distribute it.' >&2
    exit 1
else
    test "$?" -eq 1  # Fail on read errors too.
fi
