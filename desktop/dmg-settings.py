# The disk image's layout for dmgbuild (build-desktop.sh). It is written without Finder, so it is the same on any Mac and in CI,
# where Tauri's own dmg step leaves the layout out.
import os

app = defines["app"]  # noqa: F821 (dmgbuild supplies `defines`)

files = [app]
symlinks = {"Applications": "/Applications"}
icon = "icons/package.icns"
background = "dmg-background.png"
format = "UDZO"

window_rect = ((200, 120), (660, 400))
default_view = "icon-view"
show_status_bar = False
show_tab_view = False
show_toolbar = False
show_pathbar = False
show_sidebar = False
icon_size = 128
text_size = 13
icon_locations = {os.path.basename(app): (180, 150), "Applications": (480, 150)}
