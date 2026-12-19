"""Validate Finder's volume-relative background and icon layout."""
import sys
from pathlib import Path
from ds_store import DSStore, store as records
from mac_alias import Alias

# macOS 27 splits bookmarks across pBBk and pBB0. Read both as opaque data.
records.codecs.pop(b"pBBk", None)

volume = Path(sys.argv[1]).resolve()
art = volume / ".background/installation.png"
store = str(volume / ".DS_Store")
positions = {"essay recording.app": (191, 210), "Applications": (529, 210), "安装说明.txt": (594, 333)}

with DSStore.open(store, "r") as db:
    options = db["."]["icvp"]
    alias = Alias.from_bytes(options["backgroundImageAlias"])
    assert options["backgroundType"] == 2 and not db["."]["bwsp"]["ShowToolbar"]
    assert alias.target.posix_path == "/.background/installation.png"
    assert alias.target.cnid == art.stat().st_ino
    assert db["."]["pBBk"] and options["iconSize"] == 92
    assert b"/Users/" not in Path(store).read_bytes()
    for name, position in positions.items():
        assert (volume / name).exists() and tuple(db[name]["Iloc"]) == position
    assert (volume / ".VolumeIcon.icns").exists(), f"missing .VolumeIcon.icns in {list(p.name for p in volume.iterdir())}"
    print("Verified Finder background", alias.target.posix_path, ", volume icon, and all three positions")
