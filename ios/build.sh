#!/bin/sh
# Builds Aeri for iOS on a Mac with Xcode and Rust:
#   sh ios/build.sh          out/Aeri.ipa, unsigned: a sideloading tool signs it
#   sh ios/build.sh sim      out/sim/Aeri.app, a debug build for the simulator
set -eu
cd "$(dirname "$0")/.."
if [ "${1:-}" = sim ]; then
    target=aarch64-apple-ios-sim platform=iPhoneSimulator profile=dev dir=debug app=out/sim/Aeri.app
    # An Intel Mac's simulator runs Intel code.
    [ "$(uname -m)" = x86_64 ] && target=x86_64-apple-ios
else
    target=aarch64-apple-ios platform=iPhoneOS profile=release dir=release app=out/Payload/Aeri.app
fi
export IPHONEOS_DEPLOYMENT_TARGET=16.0
rustup target add "$target"

# rquickjs has bindings for Apple silicon Macs but not iOS. They're the same: the same
# headers for the same 64-bit ABI.
cargo fetch --locked --target "$target"
for b in "${CARGO_HOME:-$HOME/.cargo}"/registry/src/*/rquickjs-sys-*/src/bindings; do
    cp "$b/aarch64-apple-darwin.rs" "$b/$target.rs"
done

# openh264's build script stops at a target it doesn't know, the simulator's.
if [ "$platform" = iPhoneSimulator ]; then
    for f in "${CARGO_HOME:-$HOME/.cargo}"/registry/src/*/openh264-sys2-*/build.rs; do
        sed -i.orig 's/"" => TargetEnv::NoEnv/"" | "sim" => TargetEnv::NoEnv/' "$f"
    done
fi

cargo build --locked --profile "$profile" --target "$target"

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
# Each build is its own version: SideStore offers an update when it changes.
version=$version.${BUILD_NUMBER:-1}
rm -rf "$app"
mkdir -p "$app"
cp "target/$target/$dir/ytm-rs" "$app/ytm-rs"
sed -e "s/@VERSION@/$version/" -e "s/@BUILD@/${BUILD_NUMBER:-1}/" -e "s/@PLATFORM@/$platform/" ios/Info.plist > "$app/Info.plist"
plutil -convert binary1 "$app/Info.plist"
printf 'APPL????' > "$app/PkgInfo"
icon() { sips -s format png -z "$1" "$1" assets/icon/icon-macos.png --out "$app/$2.png" >/dev/null; }
icon 120 AppIcon60x60@2x
icon 180 AppIcon60x60@3x
icon 152 AppIcon76x76@2x~ipad
icon 167 AppIcon83.5x83.5@2x~ipad
if [ "$platform" = iPhoneOS ]; then
    (cd out && rm -f Aeri.ipa && zip -qry Aeri.ipa Payload)
    echo "out/Aeri.ipa"
fi
