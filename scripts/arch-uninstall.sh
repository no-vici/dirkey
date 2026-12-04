#!/usr/bin/env bash
set -euo pipefail

echo "Removing manual dirkey installation from /usr/local..."
sudo rm -f /usr/local/bin/dirkey
sudo rm -rf /usr/local/share/dirkey

echo "Done. You can now install via makepkg using:"
echo "  ./scripts/arch-install.sh"
