# dmgbuild settings of the RustyZoo disk image (read by dmg.sh; no Finder session needed).
# Defines: app (path of RustyZoo.app) and here (the folder of this file).
import os.path

app = defines["app"]  # noqa: F821
here = defines["here"]  # noqa: F821

format = "UDZO"
filesystem = "HFS+"
files = [app]
symlinks = {"Applications": "/Applications"}
icon = os.path.join(app, "Contents/Resources/rustyzoo.icns")
background = os.path.normpath(os.path.join(here, "../../icon/dmg/background.png"))  # background@2x.png beside it is found by dmgbuild
window_rect = ((200, 120), (660, 400))
icon_size = 128
text_size = 14
icon_locations = {"RustyZoo.app": (180, 190), "Applications": (480, 190)}
show_status_bar = False
show_tab_view = False
show_toolbar = False
show_pathbar = False
show_sidebar = False
default_view = "icon-view"
