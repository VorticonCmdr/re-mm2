#!/bin/zsh
# checkfin.sh NAME TRACK POKES : compare a race with changed values (recfin.sh recorded it) up to its end
S=/private/tmp/claude-501/s/571871207509/scratchpad; D=$S/oracle; B=${PARITY_BIN:-$S/parity/target/release/$(grep -m1 '^name' $S/parity/Cargo.toml | sed 's/.*"\(.*\)"/\1/')}
POKES=$3 $B $2 2399 $D/all/pf$1.tsv $D/cpu_t4.txt $D/all/ctl$2.bin 2>&1 | grep panicked
python3 $D/cmp.py $D/all/f$1.json $D/all/pf$1.tsv > $D/all/pf$1.res
echo "$1: port $(($(wc -l < $D/all/pf$1.tsv))) ticks, original $(python3 -c "import json;print(len(json.load(open('$D/all/f$1.json'))))"); $(tail -1 $D/all/pf$1.res)"
grep 'first diff' $D/all/pf$1.res | sed 's/.*tick *\([0-9]*\).*/\1 &/' | sort -n | cut -d' ' -f2- | head -8
