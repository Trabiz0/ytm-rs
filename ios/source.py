"""Writes the source SideStore, AltStore and LiveContainer read: python3 ios/source.py Aeri.ipa owner/repo tag [old-apps.json [ipa-url]] > apps.json

The last few versions in the old one stay listed, to go back to."""
import datetime, hashlib, json, os, plistlib, sys, zipfile

ipa, repo, tag, *rest = sys.argv[1:]
old, url = (rest + [None, None])[:2]
info = plistlib.loads(zipfile.ZipFile(ipa).read("Payload/Aeri.app/Info.plist"))
icon = f"https://raw.githubusercontent.com/{repo}/ios/assets/icon/icon-macos.png"
version = {
    "version": info["CFBundleShortVersionString"],
    "date": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
    "localizedDescription": os.environ.get("NOTES") or "A new build of Aeri for iOS.",
    "downloadURL": url or f"https://github.com/{repo}/releases/download/{tag}/Aeri.ipa",
    "size": os.path.getsize(ipa),
    "sha256": hashlib.sha256(open(ipa, "rb").read()).hexdigest(),
    "minOSVersion": info["MinimumOSVersion"],
}
older = json.load(open(old))["apps"][0]["versions"] if old else []
older = [v for v in older if v["version"] != version["version"]][:5]
app = {
    "name": "Aeri",
    "bundleIdentifier": info["CFBundleIdentifier"],
    "developerName": "grapedjuice, iOS build by " + repo.split("/")[0],
    "subtitle": "A YouTube Music player.",
    "localizedDescription": "Aeri, the desktop YouTube Music player, built for iPhone and iPad. Unofficial.",
    "iconURL": icon,
    "tintColor": "#8B5CF6",
    "category": "entertainment",
    "versions": [version, *older],
    # What older readers look at instead of the list.
    "version": version["version"],
    "versionDate": version["date"],
    "versionDescription": version["localizedDescription"],
    "downloadURL": version["downloadURL"],
    "size": version["size"],
}
source = {
    "name": "Aeri for iOS",
    "identifier": info["CFBundleIdentifier"] + ".source",
    "subtitle": "Aeri, built for iPhone and iPad.",
    "website": f"https://github.com/{repo}/tree/ios",
    "iconURL": icon,
    "tintColor": "#8B5CF6",
    "apps": [app],
    "news": [],
}
json.dump(source, sys.stdout, indent=2)
