#!/bin/sh
# Gera pacote/tacimon_<versão>_amd64.deb, para Debian 13 e Ubuntu 26.04.
set -e
cd "$(dirname "$0")"
[ "$1" = --dentro ] || exec docker run --rm -u "$(id -u):$(id -g)" -v "$PWD":/src tacimon-build sh ./empacotar.sh --dentro
cargo build --release
V=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1); ID=dev.tacimon.Tacimon
desktop-file-validate dados/$ID.desktop
appstreamcli validate --no-net dados/$ID.metainfo.xml || true
T=$(mktemp -d); R=$T/raiz; mkdir -p "$R/DEBIAN" "$T/debian"
install -Dm755 target/release/tacimon "$R/usr/bin/tacimon"
install -Dm644 dados/$ID.desktop -t "$R/usr/share/applications"
install -Dm644 dados/$ID.metainfo.xml -t "$R/usr/share/metainfo"
install -Dm644 dados/$ID.svg -t "$R/usr/share/icons/hicolor/scalable/apps"
for t in 48 128; do
  mkdir -p "$R/usr/share/icons/hicolor/${t}x$t/apps"
  rsvg-convert -w $t -h $t dados/$ID.svg -o "$R/usr/share/icons/hicolor/${t}x$t/apps/$ID.png"
done
install -Dm644 LICENSE "$R/usr/share/doc/tacimon/copyright"
install -Dm644 README.md README.pt-BR.md -t "$R/usr/share/doc/tacimon"
printf 'Source: tacimon\nPackage: tacimon\nArchitecture: amd64\n' > "$T/debian/control"
DEPS=$(cd "$T" && dpkg-shlibdeps -O raiz/usr/bin/tacimon | sed 's/^shlibs:Depends=//')
cat > "$R/DEBIAN/control" <<FIM
Package: tacimon
Version: $V
Architecture: amd64
Maintainer: Tacimon <tacimon@localhost>
Homepage: https://github.com/julianol1berato/tacimon
Section: utils
Priority: optional
Installed-Size: $(du -sk "$R/usr" | cut -f1)
Depends: $DEPS
Recommends: fonts-inter
Conflicts: vigia
Replaces: vigia
Description: widget de temperaturas, memória, disco e Docker
 Widget de tela para X11, com ícone ao lado do relógio. Mostra a temperatura do
 processador e da placa de vídeo, memória, rede, SSDs e disco, e permite
 limpar o cache de build do Docker com confirmação.
FIM
mkdir -p pacote
dpkg-deb --root-owner-group --build "$R" "pacote/tacimon_${V}_amd64.deb"
rm -rf "$T"
dpkg-deb -I "pacote/tacimon_${V}_amd64.deb"; dpkg-deb -c "pacote/tacimon_${V}_amd64.deb"
