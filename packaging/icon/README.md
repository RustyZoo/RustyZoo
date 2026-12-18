The pixel grids in `build.py` are the source of the icon; everything else here is generated.
`python3 build.py` (needs Pillow) regenerates every file in `png/`, `rustyzoo.ico`, the two layers in `AppIcon.icon/Assets/` and `AppIconDebug.icon/`.

`AppIcon.icon` is the Icon Composer icon of macOS 26 and iOS 26 (`CFBundleIconName` `AppIcon`): a two-tone background
layer and the gate on top. `car/` holds it compiled by `actool`, committed because CI and Linux have no Xcode; the
bundle scripts copy it beside the legacy `.icns` and PNG icons. After a change, on a Mac with Xcode 26 or later:

    xcrun actool AppIcon.icon --compile car/macos --platform macosx --target-device mac --minimum-deployment-target 11.0 --app-icon AppIcon --output-partial-info-plist partial.plist
    xcrun actool AppIcon.icon --compile car/ios --platform iphoneos --target-device iphone --target-device ipad --minimum-deployment-target 14.0 --app-icon AppIcon --output-partial-info-plist partial.plist

then keep only the two `Assets.car` files (actool also writes `AppIcon.icns`, PNGs and `partial.plist`, which is not needed and can be deleted). Icon Composer's
`ictool AppIcon.icon --export-image --output-file out.png --platform macOS --rendition Default --width 1024 --height 1024 --scale 1`
renders a preview.

`AppIconDebug.icon` is the blueprint variant for dev builds (same `icon.json`, gate outline and a DEV badge). Not compiled yet; on the Mac:

    xcrun actool AppIconDebug.icon --compile car/macos-debug --platform macosx --target-device mac --minimum-deployment-target 11.0 --app-icon AppIconDebug --output-partial-info-plist partial.plist
    xcrun actool AppIconDebug.icon --compile car/ios-debug --platform iphoneos --target-device iphone --target-device ipad --minimum-deployment-target 14.0 --app-icon AppIconDebug --output-partial-info-plist partial.plist

`dmg/` holds the disk image backgrounds, written by `packaging/macos/dmg/background.py`.
