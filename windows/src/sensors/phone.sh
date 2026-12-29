on=300
quiet=40
grace=20
d=/data/local/tmp
o=$d/adareva-sure
w=$d/adareva-oturum
l=$d/adareva-gunluk
g=$d/adareva-sayfa
trap '' HUP PIPE
exec 3<&0 </dev/null

note() { echo "$(date '+%d.%m %H:%M:%S') $*" >>$l; } 2>/dev/null
mine() { q=; read -r q <$w; [ "$q" = $$ ]; } 2>/dev/null
off_after() { settings put system screen_off_timeout $1; }
page() { am start -a android.intent.action.VIEW -d "$1" --es com.android.browser.application_id org.adareva.panel >/dev/null; }
light() { input keyevent KEYCODE_WAKEUP; wm dismiss-keyguard; }

ago() {
  x=${p#*$1=}
  x=${x#*\(}
  x=${x%% ms ago*}
  case $x in '' | *[!0-9]*) x=0 ;; esac
}
look() {
  p=$(dumpsys power | grep -e mWakefulness= -e mLastUserActivityTime= -e mLastWakeTime=)
  ago mLastWakeTime
  k=$x
  ago mLastUserActivityTime
  a=$x
  [ "${p#*mWakefulness=Awake}" != "$p" ]
}

dark() {
  off_after $own
  input keyevent KEYCODE_SLEEP
}

stay_dark() {
  i=0
  while [ $i -lt 18 ]; do
    sleep 10
    mine || exit
    if look; then
      [ $((a + 1500)) -lt $k ] && break
      if [ $a -gt 15000 ]; then
        note "ekran kendiliğinden yandı, yine kapatıldı"
        input keyevent KEYCODE_SLEEP
      fi
    fi
    i=$((i + 1))
  done
  rm -f $w
  exit
}

own=$(settings get system screen_off_timeout)
case $own in
'' | 0 | 86400000 | *777 | *[!0-9]*)
  own=
  { read -r own <$o; } 2>/dev/null
  case $own in '' | *[!0-9]*) own=30000 ;; esac
  ;;
*) echo $own >$o ;;
esac

if [ "$m" = kapat ]; then
  [ -f $w ] || exit
  echo $$ >$w
  dark
  echo karardi
  exec >/dev/null 2>&1
  stay_dark
fi

echo $$ >$w
if [ -s $l ]; then
  while read -r x; do echo "gunluk $x"; done <$l
  rm -f $l
fi
settings put global stay_on_while_plugged_in 0
n=$on
off_after ${n}777
light
[ -f $g ] || { : >$g; echo yeni; }
echo "hazir $(getprop ro.product.model)"

i=0
while
  b=$SECONDS
  read -r -t $quiet -u3 x
do
  mine || exit
  case $x in
  -)
    note "bilgisayar kapanıyor ya da uyuyor: ekran kapatıldı"
    dark
    echo karardi
    exec >/dev/null 2>&1
    stay_dark
    ;;
  sayfa*) page "${x#sayfa }" ;;
  yenile*)
    u=${x#yenile }
    look && [ $a -gt 15000 ] && input keyevent KEYCODE_HOME && sleep 1 && page "$u" && echo yenilendi
    ;;
  bak)
    if look && [ $a -gt 15000 ]; then
      z=$(($(screencap -p | wc -c)))
      x=$(wm size)
      x=${x##*: }
      y=$((${x%x*} * ${x#*x}))
      [ $z -lt 1000 ] || if [ $((z * 25)) -lt $y ]; then echo bos; else echo dolu; fi
    fi
    ;;
  dokun)
    x=$(wm size)
    x=${x##*: }
    y=${x#*x}
    x=${x%x*}
    case $x$y in
    '' | *[!0-9]*) ;;
    *)
      [ "$y" -lt "$x" ] && x=$y
      input tap $((x / 2)) $((x / 2))
      ;;
    esac
    ;;
  esac
  i=$(((i + 1) % 12))
  [ $i = 0 ] && input keyevent KEYCODE_CTRL_LEFT
  if ! look; then
    light
    echo uyandi
  elif [ $i = 0 ]; then
    x=$on
    [ $a -gt 20000 ] && x=$((a / 1000 + on))
    [ $x = $n ] || { n=$x; off_after ${n}777; }
  fi
done

exec >/dev/null 2>&1
if [ $((SECONDS - b)) -lt $((quiet - 2)) ]; then
  why="bağlantı koptu"
  look && off_after $((a / 1000 + grace))777
  sleep $grace
  mine || exit
  look
  dumpsys battery | grep -q "powered: true" && [ $a -gt $((grace * 900)) ] || {
    note "$why: telefon kendi hâline bırakıldı"
    off_after $own
    rm -f $w
    exit
  }
else
  why="bilgisayardan $quiet saniyedir ses yok"
fi
mine || exit
note "$why: ekran kapatıldı"
dark
stay_dark
