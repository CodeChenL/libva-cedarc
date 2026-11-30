"""Check the optional wakeup anchor before publishing it."""
from pathlib import Path
from types import SimpleNamespace
import runpy
import sys

readelf, manifest, elf, soname, rpath = sys.argv[1:]
checker = runpy.run_path(str(Path(__file__).with_name("check-cedar-abi.py")))
checker["COMMON_EXPORTS"].update(("addFramePic", "cc_sbm_wakeup_bind"))
checker["check_output"](
    SimpleNamespace(elf=Path(elf), sdk=Path(rpath), readelf=readelf, plugin="libawh265.so",
                    codec="h265-matched", soname=soname),
    checker["manifest"](Path(manifest)),
)
print("wakeup anchor: exact nine DT_NEEDED, fixed DT_RPATH, seven exports")
