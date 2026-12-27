#!/bin/zsh
# check.sh TRACK... : run the port on the recorded driving and compare (first differences, earliest first).
S=/private/tmp/claude-501/s/571871207509/scratchpad; D=$S/oracle; B=${PARITY_BIN:-$S/parity/target/release/$(grep -m1 '^name' $S/parity/Cargo.toml | sed 's/.*"\(.*\)"/\1/')}
[ -z "$PARITY_BIN" ] && { P=${PARITY_DIR:-$S/parity}; (cd $P && cargo build --release -q > $P/build.log 2>&1) || { grep -E '^error' -A9 $P/build.log; echo 'BUILD FAILED, nothing compared'; exit 1; }; B=$P/target/release/$(grep -m1 '^name' $P/Cargo.toml | sed 's/.*"\(.*\)"/\1/'); }
for T in $@; do [ -s $D/all/t$T.json ] || { echo "track $T: not recorded"; continue; }
  O=${OUT:-$D/all}/p$T.tsv; $B $T 2399 $O $D/cpu_t4.txt $D/all/ctl$T.bin 2>&1 | grep panicked
  python3 $D/cmp.py $D/all/t$T.json $O > $O.res; echo "track $T: $(tail -1 $O.res)"
  grep 'first diff' $O.res | sed 's/.*tick *\([0-9]*\).*/\1 &/' | sort -n | cut -d' ' -f2- | head -${N:-6}; done
