#!/bin/bash
# usage: hb.sh file.hex  -> builds --release to ./<name>
HEX=/private/tmp/claude-501/-Users-damaera-Code-hex/74db09bf-6a2f-430d-ab2a-fde8a60af9f1/scratchpad/hexbin/release/hex
d=$(dirname "$1"); f=$(basename "$1")
(cd "$d" && "$HEX" build --release "$f")
