#!/usr/bin/env bash
set -euo pipefail

work=$1
pkg=$2
version=$3
identifier=$4
tree="$work/root"
product="$work/product"
component="$product/vigil-component.pkg"
mkdir -p "$component"

pack() {
    (cd "$1" && find . -print0 | LC_ALL=C sort -z |
        cpio --quiet --null --create --format=odc --renumber-inodes --owner=0:0 |
        gzip -9n) > "$component/$2"
}

pack "$tree" Payload
pack "$work/scripts" Scripts
mkbom -u 0 -g 0 "$tree" "$component/Bom"
size=$(du -sk --apparent-size "$tree" | cut -f1)
count=$(find "$tree" | wc -l)
cat > "$component/PackageInfo" <<XML
<?xml version="1.0" encoding="utf-8"?>
<pkg-info overwrite-permissions="true" relocatable="false" identifier="$identifier" postinstall-action="none" version="$version" format-version="2" install-location="/" auth="root">
    <payload numberOfFiles="$count" installKBytes="$size"/>
    <bundle-version/>
    <upgrade-bundle/>
    <update-bundle/>
    <atomic-update-bundle/>
    <strict-identifier/>
    <relocate/>
    <scripts>
        <preinstall file="./preinstall" timeout="600"/>
        <postinstall file="./postinstall" timeout="600"/>
    </scripts>
</pkg-info>
XML
sed -e "s/@VERSION@/$version/g" -e "s/@IDENTIFIER@/$identifier/g" \
    -e "s/>vigil-component.pkg</ installKBytes=\"$size\" updateKBytes=\"0\">#vigil-component.pkg</" \
    packaging/macos/distribution.xml > "$product/Distribution"
bsdtar --format=xar --options xar:compression=none -cf "$pkg" -C "$product" Distribution vigil-component.pkg

mkdir "$work/check"
bsdtar -xf "$pkg" -C "$work/check"
diff -r "$product" "$work/check"
test -s "$component/Bom"
for part in Payload Scripts; do
    mkdir "$work/$part"
    (cd "$work/$part" && gzip -dc "$component/$part" | cpio -id --quiet)
done
diff -r "$tree" "$work/Payload"
diff -r "$work/scripts" "$work/Scripts"
