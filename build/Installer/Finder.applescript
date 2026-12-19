on run argv
    set basePath to item 1 of argv
    set rootFolder to POSIX file basePath as alias
    set bgFile to POSIX file (basePath & "/.background/installation.png") as alias
    tell application "Finder"
        open rootFolder
        delay 1
        set w to container window of folder rootFolder
        set current view of w to icon view
        set toolbar visible of w to false
        set statusbar visible of w to false
        set pathbar visible of w to false
        set bounds of w to {140, 120, 860, 608}
        set viewOptions to icon view options of w
        set arrangement of viewOptions to not arranged
        set icon size of viewOptions to 92
        set text size of viewOptions to 13
        set background picture of viewOptions to bgFile
        set position of item "essay recording.app" of folder rootFolder to {191, 210}
        set position of item "Applications" of folder rootFolder to {529, 210}
        set position of item "安装说明.txt" of folder rootFolder to {594, 333}
        update folder rootFolder without registering applications
        delay 2
        close w
    end tell
end run
