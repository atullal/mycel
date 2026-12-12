#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
cp Info/MycelMobile.plist Info/MycelMobileVoIP.plist
/usr/libexec/PlistBuddy -c 'Add :UIBackgroundModes: string voip' Info/MycelMobileVoIP.plist
