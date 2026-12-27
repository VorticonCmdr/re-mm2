#!/bin/zsh
# compare.sh WORK NAME : runs the original's front end and the port's on the keys in WORK/NAME.txt (made
# by gen.py with mk.py) and compares every frame, sound, race setup and file access.
# WORK holds: orig (orig.c, linked with unicorn), orig.img (the flat binary, loaded at 0x10000),
# gamefiles (a copy of the game), front_frames (the example of mm2_core), and saves of both sides to
# start from: base (names as in the game's folder, present_nvrfile.dat) and pbase (nvrfile).
# The addresses after NAME.log are where the original starts and which functions it leaves out:
# videos, logo and credits. For those: STUBS= VID=videos compare.sh WORK NAME
D=${0:a:h}; cd $1 || exit 1; n=$2
a=$(mktemp -d saves/$n.XXXX); b=$(mktemp -d saves/p$n.XXXX); cp base/* $a/; cp pbase/* $b/
./orig orig.img gamefiles $a $n.txt $n.fr $n.log 1033f ${=STUBS-"-1aba4 -1aced -3622e -1adea"}
./front_frames gamefiles $b $n.txt $n.pfr $n.plog $VID
python3 $D/cmp.py $n; python3 $D/logcmp.py $n
