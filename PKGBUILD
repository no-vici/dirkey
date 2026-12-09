# Maintainer: Dirkey Contributors
pkgname=dirkey
pkgver=0.2.0
pkgrel=1
pkgdesc="A minimal, keyboard-first terminal file manager for Linux and macOS"
arch=('x86_64' 'aarch64')
url="https://github.com/no-vici/dirkey"
license=('Apache-2.0')
depends=('gcc-libs')
makedepends=('cargo')
source=("$pkgname-$pkgver.tar.gz")
sha256sums=('SKIP')

build() {
  cd "$srcdir/$pkgname-$pkgver"
  export RUSTUP_TOOLCHAIN=stable
  export CARGO_TARGET_DIR=target
  cargo build --release --locked 2>/dev/null || cargo build --release
}

package() {
  cd "$srcdir/$pkgname-$pkgver"
  install -Dm755 "target/release/$pkgname" "$pkgdir/usr/bin/$pkgname"
  install -Dm644 "scripts/dirkey-cd.sh" "$pkgdir/usr/share/$pkgname/dirkey-cd.sh"
  install -Dm644 "scripts/dirkey-cd.fish" "$pkgdir/usr/share/$pkgname/dirkey-cd.fish"
  install -Dm644 "README.md" "$pkgdir/usr/share/doc/$pkgname/README.md"
  install -Dm644 "docs/dirkey-manual/dirkey-manual.pdf" "$pkgdir/usr/share/doc/$pkgname/dirkey-manual.pdf"
}
