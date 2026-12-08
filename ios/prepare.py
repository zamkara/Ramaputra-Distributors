"""Prepare an isolated Xcode project using only Python's standard library."""
import importlib.util
import json
import os
from pathlib import Path
import plistlib
import re
import shutil
import subprocess
import sys
from urllib.parse import urlsplit
import xml.etree.ElementTree as ET

root, work = map(Path, sys.argv[1:])
spec = importlib.util.spec_from_file_location("in_app_urls", root / "in-app-urls.py")
in_app = importlib.util.module_from_spec(spec)
spec.loader.exec_module(in_app)
url = os.environ["RPD_UPSTREAM_URL"]
parsed = urlsplit(url)
if (parsed.scheme != "https" or not parsed.hostname or parsed.username or parsed.password
        or parsed.path not in ("", "/") or parsed.query or parsed.fragment
        or any(c.isspace() for c in url)):
    raise SystemExit("RPD_UPSTREAM_URL must be an HTTPS origin without credentials, path, query or fragment.")
try:
    parsed.port
except ValueError:
    raise SystemExit("Invalid upstream port.")
bundle = os.environ["RPD_IOS_BUNDLE_ID"]
version = os.environ["RPD_VERSION_NAME"]
build = os.environ["RPD_VERSION_CODE"]
if not re.fullmatch(r"[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)+", bundle):
    raise SystemExit("Invalid iOS bundle identifier.")
if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", version):
    raise SystemExit("iOS version must contain three numeric components.")
if not re.fullmatch(r"[1-9][0-9]{0,3}", build):
    raise SystemExit("iOS build number must be between 1 and 9999.")

work.mkdir(parents=True, exist_ok=True)
shutil.copy(root / "ios/App.swift", work)
# Adapt the shared color script once at build time instead of assembling it on every launch.
bar_script = (root / "src/system-bars.js").read_text()
(work / "system-bars.js").write_text(
    "if (location.origin === " + json.dumps(url.rstrip("/")) + ") {\n"
    "window.AndroidSystemBars = { postMessage: value => "
    "window.webkit.messageHandlers.systemBars.postMessage(JSON.parse(value)) };\n"
    + bar_script + "\n}\n"
)
info = {
    "CFBundleDevelopmentRegion": "en",
    "CFBundleDisplayName": "Distributors",
    "CFBundleExecutable": "$(EXECUTABLE_NAME)",
    "CFBundleIdentifier": "$(PRODUCT_BUNDLE_IDENTIFIER)",
    "CFBundleInfoDictionaryVersion": "6.0",
    "CFBundleName": "$(PRODUCT_NAME)",
    "CFBundlePackageType": "APPL",
    "CFBundleShortVersionString": version,
    "CFBundleVersion": build,
    "LSRequiresIPhoneOS": True,
    "RPDUpstreamURL": url.rstrip("/"),
    # The addresses opened in the app, not the browser (RPD_IN_APP_URLS; in-app-urls.py validates them).
    "RPDInAppURLs": in_app.urls(),
    "UILaunchScreen": {
        "UIColorName": "LaunchBackground",
        "UIImageName": "LaunchMark",
        "UIImageRespectsSafeAreaInsets": True,
    },
    "UIApplicationSceneManifest": {
        "UIApplicationSupportsMultipleScenes": False,
        "UISceneConfigurations": {"UIWindowSceneSessionRoleApplication": [{
            "UISceneConfigurationName": "Default",
            "UISceneDelegateClassName": "$(PRODUCT_MODULE_NAME).SceneDelegate",
        }]},
    },
    "UISupportedInterfaceOrientations": [
        "UIInterfaceOrientationPortrait", "UIInterfaceOrientationLandscapeLeft",
        "UIInterfaceOrientationLandscapeRight",
    ],
    "NSLocationWhenInUseUsageDescription": "Your location is used when you request location features on the distributor website.",
    "NSCameraUsageDescription": "The camera is used when you choose to capture an attachment.",
    "NSMicrophoneUsageDescription": "The microphone is used when you choose to record an attachment.",
}
# Push needs a paid Apple team and a profile with the Push Notifications capability, so it is opt-in: without it the
# app asks nothing and builds (also unsigned) as before.
push = os.environ.get("RPD_IOS_PUSH") == "1"
development = os.environ.get("RPD_IOS_DEVELOPMENT_PROJECT") == "1"
if push:
    info["RPDPushEnvironment"] = "sandbox" if development else "production"
    with (work / "RPD.entitlements").open("wb") as stream:
        plistlib.dump({"aps-environment": "development" if development else "production"}, stream)
with (work / "Info.plist").open("wb") as stream:
    plistlib.dump(info, stream)
with (work / "PrivacyInfo.xcprivacy").open("wb") as stream:
    plistlib.dump({
        "NSPrivacyTracking": False, "NSPrivacyTrackingDomains": [],
        "NSPrivacyCollectedDataTypes": [], "NSPrivacyAccessedAPITypes": [],
    }, stream)

# Rasterize the existing vector mark with CoreGraphics, without image dependencies.
ns = "{http://schemas.android.com/apk/res/android}"
resources = ET.parse(root / "res/values/values.xml")
background = resources.find("./color[@name='launch_background']")
if background is None or not re.fullmatch(r"#[0-9a-fA-F]{6}", (background.text or "").strip()):
    raise SystemExit("launch_background must be a six-digit RGB color.")
background_hex = background.text.strip().lstrip("#")
background_rgb = [int(background_hex[index:index + 2], 16) for index in (0, 2, 4)]
vector = ET.parse(root / "res/drawable/ic_launcher_foreground.xml")
mark_attributes = vector.find(".//path").attrib
foreground = mark_attributes[ns + "fillColor"]
if not re.fullmatch(r"#[0-9a-fA-F]{6}", foreground):
    raise SystemExit("Launcher foreground must be a six-digit RGB color.")
foreground_rgb = [int(foreground[index:index + 2], 16) for index in (1, 3, 5)]
path = mark_attributes[ns + "pathData"]
tokens = re.findall(r"[MLCZ]|-?\d+(?:\.\d+)?", path)
commands = []
i = 0
while i < len(tokens):
    command = tokens[i]
    i += 1
    count = {"M": 2, "L": 2, "C": 6, "Z": 0}[command]
    values = tokens[i:i + count]
    i += count
    def point(offset):
        return f"CGPoint(x: {values[offset]}, y: {values[offset + 1]})"
    if command == "M":
        commands.append(f"mark.move(to: {point(0)})")
    elif command == "L":
        commands.append(f"mark.addLine(to: {point(0)})")
    elif command == "C":
        commands.append(f"mark.addCurve(to: {point(4)}, control1: {point(0)}, control2: {point(2)} )")
    else:
        commands.append("mark.closeSubpath()")
assets = work / "Assets.xcassets"
icons = assets / "AppIcon.appiconset"
icons.mkdir(parents=True)
(assets / "Contents.json").write_text(json.dumps({"info": {"author": "xcode", "version": 1}}))
(icons / "Contents.json").write_text(json.dumps({
    "images": [{"filename": "Icon.png", "idiom": "universal", "platform": "ios", "size": "1024x1024"}],
    "info": {"author": "xcode", "version": 1},
}))
# Reverse the repository's neutral palette in light mode; keep the brand background in dark mode.
launch_color = assets / "LaunchBackground.colorset"
launch_color.mkdir()
def color_entry(rgb, dark=False):
    entry = {"idiom": "universal", "color": {"color-space": "srgb", "components": {
        channel: str(value / 255) for channel, value in zip(("red", "green", "blue"), rgb)
    }}}
    entry["color"]["components"]["alpha"] = "1.0"
    if dark:
        entry["appearances"] = [{"appearance": "luminosity", "value": "dark"}]
    return entry

night_background_rgb = background_rgb
for night_resource in sorted((root / "res/values-night").glob("*.xml")):
    night_color = ET.parse(night_resource).find("./color[@name='launch_background']")
    if night_color is not None:
        value = (night_color.text or "").strip()
        if not re.fullmatch(r"#[0-9a-fA-F]{6}", value):
            raise SystemExit("Night launch_background must be a six-digit RGB color.")
        night_background_rgb = [int(value[i:i + 2], 16) for i in (1, 3, 5)]
        break
(launch_color / "Contents.json").write_text(json.dumps({
    "colors": [color_entry(foreground_rgb), color_entry(night_background_rgb, dark=True)], "info": {"author": "xcode", "version": 1},
}))
launch_image = assets / "LaunchMark.imageset"
launch_image.mkdir()
(launch_image / "Contents.json").write_text(json.dumps({
    "images": [
        {"filename": "LaunchMarkLight.png", "idiom": "universal", "scale": "3x"},
        {"filename": "LaunchMarkDark.png", "idiom": "universal", "scale": "3x",
         "appearances": [{"appearance": "luminosity", "value": "dark"}]},
    ],
    "info": {"author": "xcode", "version": 1},
}))

swift = """
import CoreGraphics
import ImageIO
import UniformTypeIdentifiers
import Foundation
guard let context = CGContext(data: nil, width: 1024, height: 1024,
    bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpaceCreateDeviceRGB(),
    bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue) else { fatalError("Bitmap allocation failed") }
context.setFillColor(CGColor(red: __RED__.0 / 255, green: __GREEN__.0 / 255, blue: __BLUE__.0 / 255, alpha: 1))
context.fill(CGRect(x: 0, y: 0, width: 1024, height: 1024))
context.translateBy(x: 256, y: 755)
context.scaleBy(x: 1, y: -1)
let mark = CGMutablePath()
""" + "\n".join(commands) + """
context.addPath(mark)
context.setFillColor(CGColor(red: __FG_RED__.0 / 255, green: __FG_GREEN__.0 / 255, blue: __FG_BLUE__.0 / 255, alpha: 1))
context.fillPath()
func writePNG(_ context: CGContext, to path: String) {
    guard let image = context.makeImage(),
          let destination = CGImageDestinationCreateWithURL(
            URL(fileURLWithPath: path) as CFURL,
            UTType.png.identifier as CFString, 1, nil) else { fatalError("PNG creation failed") }
    CGImageDestinationAddImage(destination, image, nil)
    guard CGImageDestinationFinalize(destination) else { fatalError("PNG write failed") }
}
writePNG(context, to: CommandLine.arguments[1])
func writeSplash(_ color: CGColor, to path: String) {
    guard let splash = CGContext(data: nil, width: 288, height: 288,
        bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpaceCreateDeviceRGB(),
        bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { fatalError("Bitmap allocation failed") }
    splash.translateBy(x: 60, y: 223)
    splash.scaleBy(x: 168 / 512.0, y: -168 / 512.0)
    splash.addPath(mark)
    splash.setFillColor(color)
    splash.fillPath()
    writePNG(splash, to: path)
}
writeSplash(CGColor(red: __RED__.0 / 255, green: __GREEN__.0 / 255, blue: __BLUE__.0 / 255, alpha: 1),
            to: CommandLine.arguments[2])
writeSplash(CGColor(red: __FG_RED__.0 / 255, green: __FG_GREEN__.0 / 255, blue: __FG_BLUE__.0 / 255, alpha: 1),
            to: CommandLine.arguments[3])
"""
for placeholder, component in zip(("__RED__", "__GREEN__", "__BLUE__"), background_rgb):
    swift = swift.replace(placeholder, str(component))
for placeholder, component in zip(("__FG_RED__", "__FG_GREEN__", "__FG_BLUE__"), foreground_rgb):
    swift = swift.replace(placeholder, str(component))
(work / "icon.swift").write_text(swift)
subprocess.run(["xcrun", "swift", "-module-cache-path", str(work / "ModuleCache"), str(work / "icon.swift"), str(icons / "Icon.png"), str(launch_image / "LaunchMarkLight.png"), str(launch_image / "LaunchMarkDark.png")], check=True)

# Stable IDs and one target keep the generated project small and inspectable.
def uid(number):
    return f"{number:024X}"
objects = {}
def add(number, isa, **fields):
    objects[uid(number)] = {"isa": isa, **fields}
    return uid(number)
def ref(number):
    return uid(number)
add(1, "PBXProject", attributes={"LastUpgradeCheck": "1600"},
    buildConfigurationList=ref(2), compatibilityVersion="Xcode 14.0",
    developmentRegion="en", knownRegions=["en", "Base"], mainGroup=ref(3),
    productRefGroup=ref(4), projectDirPath="", projectRoot="", targets=[ref(5)])
add(2, "XCConfigurationList", buildConfigurations=[ref(6)], defaultConfigurationIsVisible=0, defaultConfigurationName="Release")
add(3, "PBXGroup", children=[ref(n) for n in (10, 11, 12, 13, 4)], sourceTree="<group>")
add(4, "PBXGroup", children=[ref(14)], name="Products", sourceTree="<group>")
add(5, "PBXNativeTarget", buildConfigurationList=ref(7), buildPhases=[ref(8), ref(9)],
    buildRules=[], dependencies=[], name="RPD", productName="Distributor Ramaputra",
    productReference=ref(14), productType="com.apple.product-type.application")
settings = {
    "SDKROOT": "iphoneos", "IPHONEOS_DEPLOYMENT_TARGET": "16.0",
    "SWIFT_VERSION": "5.0", "SWIFT_STRICT_CONCURRENCY": "complete",
    "SWIFT_OPTIMIZATION_LEVEL": "-Osize", "SWIFT_COMPILATION_MODE": "wholemodule",
    "CLANG_ENABLE_MODULES": "YES", "CLANG_ENABLE_OBJC_ARC": "YES",
    "DEAD_CODE_STRIPPING": "YES", "STRIP_INSTALLED_PRODUCT": "YES",
    "COPY_PHASE_STRIP": "YES", "STRIP_SWIFT_SYMBOLS": "YES",
    "DEPLOYMENT_POSTPROCESSING": "YES",
    "ENABLE_USER_SCRIPT_SANDBOXING": "YES", "DEBUG_INFORMATION_FORMAT": "dwarf-with-dsym",
}
add(6, "XCBuildConfiguration", buildSettings=settings, name="Release")
add(7, "XCConfigurationList", buildConfigurations=[ref(15)], defaultConfigurationIsVisible=0, defaultConfigurationName="Release")
add(8, "PBXSourcesBuildPhase", buildActionMask=2147483647, files=[ref(16)], runOnlyForDeploymentPostprocessing=0)
add(9, "PBXResourcesBuildPhase", buildActionMask=2147483647, files=[ref(n) for n in (17, 18, 19)], runOnlyForDeploymentPostprocessing=0)
for n, path, kind in [(10, "App.swift", "sourcecode.swift"), (11, "system-bars.js", "sourcecode.javascript"),
                       (12, "Assets.xcassets", "folder.assetcatalog"), (13, "PrivacyInfo.xcprivacy", "text.xml")]:
    add(n, "PBXFileReference", lastKnownFileType=kind, path=path, sourceTree="<group>")
add(14, "PBXFileReference", explicitFileType="wrapper.application", path="Distributor Ramaputra.app", sourceTree="BUILT_PRODUCTS_DIR")
add(15, "XCBuildConfiguration", name="Release", buildSettings={
    "PRODUCT_NAME": "Distributor Ramaputra", "PRODUCT_BUNDLE_IDENTIFIER": bundle,
    "INFOPLIST_FILE": "Info.plist", "TARGETED_DEVICE_FAMILY": "1,2",
    "ASSETCATALOG_COMPILER_APPICON_NAME": "AppIcon",
    "CODE_SIGN_STYLE": "Automatic" if os.environ.get("RPD_IOS_DEVELOPMENT_PROJECT") == "1" else "Manual", "LD_RUNPATH_SEARCH_PATHS": "$(inherited) @executable_path/Frameworks",
})
if push:
    objects[uid(15)]["buildSettings"]["CODE_SIGN_ENTITLEMENTS"] = "RPD.entitlements"
for n, source in [(16, 10), (17, 11), (18, 12), (19, 13)]:
    add(n, "PBXBuildFile", fileRef=ref(source))
project = work / "RPD.xcodeproj"
project.mkdir()
with (project / "project.pbxproj").open("wb") as stream:
    plistlib.dump({"archiveVersion": "1", "classes": {}, "objectVersion": "56", "objects": objects, "rootObject": ref(1)}, stream)
schemes = project / "xcshareddata/xcschemes"
schemes.mkdir(parents=True)
(schemes / "RPD.xcscheme").write_text(f"""<?xml version="1.0" encoding="UTF-8"?>
<Scheme LastUpgradeVersion="1600" version="1.3">
<BuildAction parallelizeBuildables="YES" buildImplicitDependencies="YES"><BuildActionEntries>
<BuildActionEntry buildForTesting="YES" buildForRunning="YES" buildForProfiling="YES" buildForArchiving="YES" buildForAnalyzing="YES">
<BuildableReference BuildableIdentifier="primary" BlueprintIdentifier="{ref(5)}" BuildableName="Distributor Ramaputra.app" BlueprintName="RPD" ReferencedContainer="container:RPD.xcodeproj"/>
</BuildActionEntry></BuildActionEntries></BuildAction>
<LaunchAction buildConfiguration="Release" launchStyle="0" useCustomWorkingDirectory="NO" ignoresPersistentStateOnLaunch="NO" debugDocumentVersioning="YES" debugServiceExtension="internal" allowLocationSimulation="YES">\n<BuildableProductRunnable runnableDebuggingMode="0">\n<BuildableReference BuildableIdentifier="primary" BlueprintIdentifier="{ref(5)}" BuildableName="Distributor Ramaputra.app" BlueprintName="RPD" ReferencedContainer="container:RPD.xcodeproj"/>\n</BuildableProductRunnable></LaunchAction>
<ProfileAction buildConfiguration="Release" shouldUseLaunchSchemeArgsEnv="YES" savedToolIdentifier="" useCustomWorkingDirectory="NO" debugDocumentVersioning="YES"/>
<AnalyzeAction buildConfiguration="Release"/>
<ArchiveAction buildConfiguration="Release" revealArchiveInOrganizer="YES"/>
</Scheme>
""")
