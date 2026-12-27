#!/bin/sh
# Copy the artwork that the Mac app also uses into the app. Exact does not take
# links, so run this before the first build and after the artwork changes.
set -eu
cd "$(dirname "$0")"
rm -rf assets
mkdir -p assets/merchants assets/coins assets/banks assets/other
cp ../../assets/merchants/*.svg ../../assets/merchants/*.png assets/merchants/
cp ../../assets/coins/*.svg assets/coins/
cp ../../crates/integrations/assets/*.svg assets/banks/
cp ../../assets/lang-schwarz.svg assets/other/
cp ../../assets/Momoni-iPhone.png assets/icon.png

# Exact draws the picture of an SVG while it builds, and only for files that a
# contract shows as an image. Rust picks logos while the app runs, so name each
# one here. Nothing of this is ever on screen.
{
  echo '// Written by assets.sh. Do not edit.'
  echo 'component Drawings:'
  printf '  state drawings = ['
  printf '"%s", ' assets/*/*.svg | sed 's/, $//'
  echo ']'
  echo '  view:'
  echo '    scroll display="none":'
  echo '      if drawings.length == 0:'
  echo '        for drawing in drawings key=drawing:'
  echo '          image drawing alt=""'
} > drawings.contract
