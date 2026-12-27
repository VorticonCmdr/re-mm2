#!/bin/zsh
# recfin.sh NAME TRACK TICKS POKES : one recording with changed values, on port 8390
S=/private/tmp/claude-501/s/571871207509/scratchpad; D=$S/oracle; R=/Users/valentin/projects/dosgames/mm2/dosbox-test; cd $D
export POKES=$4
for try in 1 2 3; do
  PID=$(cat pid4 2>/dev/null); [ -n "$PID" ] && ps -p $PID -o command= | grep -q 'webserver_port=8390' && kill $PID; sleep 2
  mkdir -p $S/dbx-home4
  HOME=$S/dbx-home4 XDG_CONFIG_HOME=$S/dbx-home4 SDL_VIDEODRIVER=dummy SDL_AUDIODRIVER=dummy nohup /Users/valentin/projects/emulator/dosbox-automation/build-debugger/dosbox_with_debugger --noprimaryconf --nolocalconf --set webserver_enabled=true --set webserver_port=8390 --set webserver_require_auth=false -c "mount c $R/tmp-copies/c3" -c "mount d $R/cd -t cdrom" -c "c:" -c "cd \\mm2" -c "mm2" > $S/dbx4.log 2>&1 &
  echo $! > pid4; sleep 33
  DOSBOX_URL=http://127.0.0.1:8390 PYTHONDONTWRITEBYTECODE=1 timeout 240 python3 capture_fin.py $2 $3 all/rawf$1.json all/ctl$2.bin > all/capf$1.log 2>&1
  python3 -c "
import json;O=json.load(open('all/rawf$1.json'));assert len(O)>50;json.dump(O[1:],open('all/f$1.json','w'))" 2>/dev/null && break
done
PID=$(cat pid4); ps -p $PID -o command= | grep -q 'webserver_port=8390' && kill $PID
echo "$1: $(grep -E 'captured|no stop' all/capf$1.log | tr '\n' ' ')"
