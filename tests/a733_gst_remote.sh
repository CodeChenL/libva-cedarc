# Executed over SSH by a733_gst_matrix.py with the controller IP flock held.
set -euo pipefail
umask 077
export LC_ALL=C PATH=/usr/sbin:/usr/bin:/sbin:/bin
exec 3>&1 1>&2
hold() { echo "HOLD: $*"; exit 75; }
boot=$(cat /proc/sys/kernel/random/boot_id)
echo "BOARD_ADMISSION=started boot=$boot kernel=$(uname -r)"

irqs() {
    awk 'NR==1{n=NF} $NF=="cedar_dev" || $NF=="cedar_dev_ve2"{
      s=0; for(i=2;i<=n+1;i++){if($i !~ /^[0-9]+$/)exit 1; s+=$i} a[$NF]=s
    } END{if(length(a)!=2)exit 1; print a["cedar_dev"],a["cedar_dev_ve2"]}' /proc/interrupts
}
gate() {
    local refs pm0 pm2 holders rc=0 media counters
    refs=$(cat /sys/module/sunxi_ve/refcnt) || return 1
    pm0=$(cat /sys/bus/platform/devices/1c0e000.ve/power/runtime_status) || return 1
    pm2=$(cat /sys/bus/platform/devices/1c10000.ve2/power/runtime_status) || return 1
    counters=$(irqs) || return 1
    holders=$(fuser /dev/cedar_dev /dev/cedar_dev_ve2 2>&1) || rc=$?
    media=$(pgrep -l '^(gdb|ffmpeg|ffplay|gst-launch|gst-play|stream_decode|native_hevc|native_h264|encode_prime|vlc|mpv)') ||
        [[ $? == 1 ]] || return 1
    echo "$1 refs=$refs pm0=$pm0 pm2=$pm2 fuser=$rc:$holders media=$media irq=$counters"
    [[ $(cat /proc/sys/kernel/random/boot_id) == "$boot" && $refs == 0 && $pm0 =~ ^(active|suspended)$ &&
       $pm2 == suspended && $rc == 1 && -z $holders && -z $media ]]
}

gate admission || hold 'board not idle'
base_irq=$(irqs)
for node in /dev/null /dev/cedar_dev /dev/dri/renderD128 /dev/dma_heap/system; do
    [[ -c $node && -r $node && -w $node ]] || hold "device access unavailable: $node"
done
stage=$(mktemp -d "$HOME/.cedar-gst-matrix.XXXXXXXX")
cd "$stage"
cleanup() {
    local rc=$? clean=1
    trap - EXIT
    set +e
    gate aftermath || clean=0
    if [[ -s runtime.log ]]; then sha256sum --strict --status -c runtime.log || clean=0; fi
    find . -maxdepth 1 -type f \( -name '*.log' -o -name '*.json' -o -name '*.jsonl' -o -name '*.sha256' -o -name '*.trace*' \) -print0 |
        tar --null -T - -czf - >&3 || clean=0
    if (( clean )); then
        cd "$HOME" && rm -r -- "$stage" && [[ ! -e $stage ]] && echo stage_cleaned=1 || clean=0
    fi
    (( clean )) || { echo "cleanup HOLD: $stage"; exit 75; }
    exit "$rc"
}
trap cleanup EXIT
ulimit -c 0
lib=/usr/lib/aarch64-linux-gnu
conf=/etc/xdg/gstomx-allwinner.conf
[[ -f $conf && -r $conf ]] || hold 'system OMX configuration unavailable'
[[ -f /etc/cedarc.conf && -r /etc/cedarc.conf ]] || hold 'system CedarC configuration unavailable'

printf 'READY\n' >&3
tar --no-same-owner --no-same-permissions -xf - || hold 'transfer incomplete'
sha256sum --strict -c payload.sha256 || hold 'payload digest mismatch'
if [[ -f expected-runtime.sha256 ]]; then
    sha256sum --strict -c expected-runtime.sha256 || hold 'qualified runtime digest mismatch'
fi
gate after_transfer || hold 'VE activity during transfer'
[[ $(irqs) == "$base_irq" ]] || hold 'IRQ drift during transfer'

driver_dir=$lib/dri
if [[ -f driver.deb ]]; then
    # shellcheck disable=SC2016 # dpkg-deb expands its own field names.
    dpkg-deb -W --showformat='${Package}\t${Architecture}\t${Version}\n' ./driver.deb >driver-package.log \
        || hold 'package metadata unreadable'
    [[ $(cut -f1,2 driver-package.log) == $'libva-cedarc\tarm64' ]] || hold 'unexpected driver package'
    cmp -s driver-package.expected driver-package.log || hold 'package metadata mismatch'
    sha256sum ./driver.deb >>driver-package.log
    dpkg-deb -x ./driver.deb package || hold 'package extraction failed'
    driver_dir=$stage/package$lib/dri
fi
[[ -f $driver_dir/cedarc_rs_drv_video.so ]] || hold 'VA driver unavailable'
mkdir config
ln -s "$conf" config/gstomx.conf
gst_env=(env -i "HOME=$HOME" "PATH=$PATH" LC_ALL=C GST_DEBUG_NO_COLOR=1
         "GST_OMX_CONFIG_DIR=$stage/config" "GST_REGISTRY_1_0=$stage/registry.bin"
         LIBVA_DRIVER_NAME=cedarc_rs "LIBVA_DRIVERS_PATH=$driver_dir"
         GST_VA_ALL_DRIVERS=1 GST_VAAPI_ALL_DRIVERS=1)
dpkg-query -W -f='${binary:Package} ${Version} ${db:Status-Status}\n' \
    libva-cedarc libva2 libcedarc-dev-2.0.0-arm64 libgstreamer1.0-0 gstreamer1.0-tools gstreamer1.0-plugins-bad \
    gstreamer1.0-plugins-base gstreamer1.0-plugins-good 'gstreamer1.0-omx*' gstreamer1.0-vaapi \
    >versions.log 2>&1 || :
if [[ ! -f driver.deb ]]; then
    grep -Eq '^libva-cedarc(:arm64)? .* installed$' versions.log || hold 'libva-cedarc is not installed'
fi
shopt -s nullglob
grep -E '^[[:space:]]*enable_scaledown_while_4k[[:space:]]*=' /etc/cedarc.conf || :
runtime_files=(/etc/cedarc.conf "$conf" /usr/bin/gst-inspect-1.0
    "$driver_dir"/cedarc_rs_drv_video.so "$driver_dir"/libcedarc_va_fbm*.so
    "$lib"/lib{gstreamer-1.0,va,va-drm,va-x11,va-wayland}.so.*
    "$lib"/lib{OmxCore,OmxVdec,VE,fbm,cdc_base,sbm,videoengine,MemAdapter,vdecoder,vdecVcs}.so
    "$lib"/libaw*.so "$lib"/gstreamer-1.0/libgst{omx,omx-allwinner,va,vaapi,debugutilsbad,coreelements}.so)
for file in "${runtime_files[@]}"; do
    if [[ -f $file ]]; then sha256sum "$file"; fi
done >runtime.log
"${gst_env[@]}" gst-inspect-1.0 --gst-disable-segtrap fpsdisplaysink >fpsdisplay-inspect.log 2>&1 || hold 'fpsdisplaysink unavailable'
for plugin in omx va vaapi; do
    "${gst_env[@]}" gst-inspect-1.0 --gst-disable-segtrap --plugin "$plugin" >>registry.log 2>&1 || :
done
gate before_matrix || hold 'VE activity before matrix'
[[ $(irqs) == "$base_irq" ]] || hold 'IRQ drift before matrix'
"${gst_env[@]}" /usr/bin/python3 -B -u a733_gst_board.py "$boot" "$base_irq"
