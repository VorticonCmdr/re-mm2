#!/bin/zsh
S=/private/tmp/claude-501/s/571871207509/scratchpad; D=$S/oracle; R=/Users/valentin/projects/dosgames/mm2/dosbox-test
mkdir -p $D/all; cd $D
for T in $@; do
  [ -s all/t$T.json ] && continue
  [ -s all/ctl$T.bin ] || ./runner_frozen $T 2400 all/first$T.tsv - all/ctl$T.bin >all/gen$T.log 2>&1 || { echo "track $T: no control file: $(tail -1 all/gen$T.log)"; continue; }
  PID=$(cat pid); ps -p $PID -o command= | grep -q 'webserver_port=8387' && kill $PID; sleep 3
  HOME=$S/dbx-home XDG_CONFIG_HOME=$S/dbx-home SDL_VIDEODRIVER=dummy SDL_AUDIODRIVER=dummy nohup /Users/valentin/projects/emulator/dosbox-automation/build-debugger/dosbox_with_debugger --noprimaryconf --nolocalconf --set webserver_enabled=true --set webserver_port=8387 --set webserver_require_auth=false -c "mount c $R/c" -c "mount d $R/cd -t cdrom" -c "c:" -c "cd \\mm2" -c "mm2" > $S/dbx.log 2>&1 &
  echo $! > pid; sleep 33
  DOSBOX_URL=http://127.0.0.1:8387 PYTHONDONTWRITEBYTECODE=1 timeout 240 python3 capture_vars.py $T 2400 all/raw$T.json all/ctl$T.bin > all/cap$T.log 2>&1
  python3 -c "
import json;O=json.load(open('all/raw$T.json'));json.dump(O[1:],open('all/t$T.json','w'))" 2>/dev/null && rm -f all/raw$T.json
  [ $(stat -f %z all/t$T.json 2>/dev/null || echo 0) -lt 100000 ] && rm -f all/t$T.json
  echo "track $T: $(grep -E 'captured|no stop|not on|Error' all/cap$T.log | head -2 | tr '\n' ' ')"
done
echo BULK DONE
