#!/bin/sh
# build-appimage.sh — empacota o binário Linux do MyWebCam v1.0.0 em AppImage type 2.
#
# Reproduzível: ferramenta fixada por versão + sha256 oficial (GitHub release da
# organização AppImage), layout de AppDir fixo e timestamps normalizados via
# SOURCE_DATE_EPOCH.
#
# Não instala nada no sistema: appimagetool é baixado para um cache e executado
# pela árvore extraída com --appimage-extract (não depende de FUSE).
#
# Uso:
#   ./build-appimage.sh                       # ELF e saída padrão em ~/Downloads
#   ./build-appimage.sh --elf /caminho/bin --out /caminho/MyWebCam.AppImage
#   ./build-appimage.sh --expect-elf-sha256 <sha256>   # exige o ELF exato
#
# Variáveis de ambiente:
#   VERSION, CACHE_DIR, WORK_DIR, KEEP_WORK, SOURCE_DATE_EPOCH
set -eu

# ---------------------------------------------------------------- constantes --
APPIMAGETOOL_VERSION='1.9.1'
APPIMAGETOOL_URL="https://github.com/AppImage/appimagetool/releases/download/${APPIMAGETOOL_VERSION}/appimagetool-x86_64.AppImage"
# sha256 publicado pelo GitHub como digest do asset (release tag 1.9.1, 2025-11-18)
APPIMAGETOOL_SHA256='ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0'

VERSION=${VERSION:-1.0.0}
ELF=${ELF:-$HOME/Downloads/MyWebCam-v1.0.0-linux-x86_64}
OUT=${OUT:-$(dirname -- "$ELF")/MyWebCam-v${VERSION}-linux-x86_64.AppImage}
CACHE_DIR=${CACHE_DIR:-$HOME/.cache/mywebcam-appimage}
EXPECT_ELF_SHA256=${EXPECT_ELF_SHA256:-}
# epoch fixo para que duas execuções produzam o mesmo payload (override livre)
SOURCE_DATE_EPOCH=${SOURCE_DATE_EPOCH:-1700000000}
export SOURCE_DATE_EPOCH

SCRIPT_DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
APP_RUN_SRC=$SCRIPT_DIR/AppRun
DESKTOP_SRC=$SCRIPT_DIR/mywebcam.desktop
REPO_DIR=$(dirname -- "$SCRIPT_DIR")

usage() { sed -n '2,20p' "$0" | sed 's/^# \{0,1\}//'; exit "${1:-0}"; }

while [ $# -gt 0 ]; do
    case $1 in
        --elf) ELF=$2; shift 2 ;;
        --out) OUT=$2; shift 2 ;;
        --version) VERSION=$2; shift 2 ;;
        --cache-dir) CACHE_DIR=$2; shift 2 ;;
        --work-dir) WORK_DIR=$2; shift 2 ;;
        --expect-elf-sha256) EXPECT_ELF_SHA256=$2; shift 2 ;;
        --keep-work) KEEP_WORK=1; shift ;;
        -h|--help) usage 0 ;;
        *) echo "argumento desconhecido: $1" >&2; usage 2 ;;
    esac
done

log() { printf '==> %s\n' "$*"; }
die() { printf 'ERRO: %s\n' "$*" >&2; exit 1; }

# ------------------------------------------------------------- pré-condições --
for tool in curl file sha256sum install readlink touch mkdir dirname; do
    command -v "$tool" >/dev/null 2>&1 || die "ferramenta ausente: $tool"
done

[ -f "$ELF" ] || die "ELF nao encontrado: $ELF"
[ -x "$ELF" ] || die "ELF sem permissao de execucao: $ELF"
file -b "$ELF" | grep -q 'ELF 64-bit LSB.*x86-64' || die "ELF nao e x86-64: $(file -b "$ELF")"
[ -f "$APP_RUN_SRC" ] || die "AppRun ausente em $APP_RUN_SRC"
[ -f "$DESKTOP_SRC" ] || die "desktop file ausente em $DESKTOP_SRC"

ELF_SHA=$(sha256sum "$ELF" | cut -d' ' -f1)
log "ELF: $ELF"
log "ELF sha256: $ELF_SHA"
if [ -n "$EXPECT_ELF_SHA256" ] && [ "$ELF_SHA" != "$EXPECT_ELF_SHA256" ]; then
    die "sha256 do ELF diferente do esperado (esperado $EXPECT_ELF_SHA256)"
fi
if file -b "$ELF" | grep -qi 'not stripped'; then
    log "aviso: ELF nao esta stripped (release normalmente esta)"
fi

# ------------------------------------------------- appimagetool (pin + sha256) --
mkdir -p -- "$CACHE_DIR"
TOOL_IMAGE=$CACHE_DIR/appimagetool-${APPIMAGETOOL_VERSION}-x86_64.AppImage
TOOL_TREE=$CACHE_DIR/appimagetool-${APPIMAGETOOL_VERSION}-x86_64
if [ ! -f "$TOOL_IMAGE" ] || [ "$(sha256sum "$TOOL_IMAGE" | cut -d' ' -f1)" != "$APPIMAGETOOL_SHA256" ]; then
    log "baixando appimagetool ${APPIMAGETOOL_VERSION} (GitHub AppImage/appimagetool)"
    curl -fsSL --retry 3 --max-time 300 -o "$TOOL_IMAGE.part" "$APPIMAGETOOL_URL" \
        || die "falha no download do appimagetool"
    mv -f -- "$TOOL_IMAGE.part" "$TOOL_IMAGE"
fi
GOT_SHA=$(sha256sum "$TOOL_IMAGE" | cut -d' ' -f1)
[ "$GOT_SHA" = "$APPIMAGETOOL_SHA256" ] || die "sha256 do appimagetool invalido: $GOT_SHA"
log "appimagetool sha256 confere: $GOT_SHA"
chmod 755 -- "$TOOL_IMAGE"

if [ ! -x "$TOOL_TREE/squashfs-root/AppRun" ]; then
    log "extraindo appimagetool (sem FUSE)"
    rm -rf -- "$TOOL_TREE"
    mkdir -p -- "$TOOL_TREE"
    ( cd -- "$TOOL_TREE" && "$TOOL_IMAGE" --appimage-extract >/dev/null ) \
        || die "falha ao extrair appimagetool"
fi
TOOL=$TOOL_TREE/squashfs-root/AppRun
[ -x "$TOOL" ] || die "appimagetool extraido nao executavel: $TOOL"
log "appimagetool: $($TOOL --version 2>&1 | head -1)"

# ------------------------------------------------------------------- AppDir ---
# Always create a disposable child; never delete a caller-supplied directory.
WORK_PARENT=${WORK_DIR:-${TMPDIR:-/tmp}}
mkdir -p -- "$WORK_PARENT"
WORK_DIR=$(mktemp -d "$WORK_PARENT/mywebcam-appimage.XXXXXX")
if [ -z "${KEEP_WORK:-}" ]; then
    trap 'rm -rf -- "$WORK_DIR"' EXIT INT TERM
fi
APPDIR=$WORK_DIR/MyWebCam.AppDir
rm -rf -- "$APPDIR"
mkdir -p -- "$APPDIR"

log "montando AppDir em $APPDIR"
install -Dm755 "$ELF"                  "$APPDIR/usr/bin/mywebcam"
install -Dm755 "$APP_RUN_SRC"          "$APPDIR/AppRun"
install -Dm644 "$DESKTOP_SRC"          "$APPDIR/mywebcam.desktop"
install -Dm644 "$DESKTOP_SRC"          "$APPDIR/usr/share/applications/mywebcam.desktop"

ICON_SRC=$REPO_DIR/assets/icon.png
ICON_SRC=${ICON:-$ICON_SRC}
if [ ! -f "$ICON_SRC" ]; then
    die "icone nao encontrado: $ICON_SRC"
fi
install -Dm644 "$ICON_SRC"             "$APPDIR/mywebcam.png"
install -Dm644 "$ICON_SRC"             "$APPDIR/usr/share/icons/hicolor/256x256/apps/mywebcam.png"
ln -sfn mywebcam.png                   "$APPDIR/.DirIcon"

for doc in README-LINUX.md LICENSE; do
    if [ -f "$REPO_DIR/$doc" ]; then
        install -Dm644 "$REPO_DIR/$doc" "$APPDIR/usr/share/doc/mywebcam/$doc"
    fi
done

# marca a versão empacotada no desktop entry (sem editar o arquivo fonte)
printf 'X-AppImage-Version=%s\n' "$VERSION" >> "$APPDIR/mywebcam.desktop"
printf 'X-AppImage-Version=%s\n' "$VERSION" >> "$APPDIR/usr/share/applications/mywebcam.desktop"

# timestamps normalizados (reprodutibilidade)
find "$APPDIR" -exec touch -h -d "@$SOURCE_DATE_EPOCH" {} + 2>/dev/null || \
    find "$APPDIR" -exec touch -h -t 202311142213.20 {} +

log "conteudo do AppDir:"
( cd -- "$APPDIR" && find . -mindepth 1 | LC_ALL=C sort | sed 's/^/    /' )

# --------------------------------------------------------------- empacotar ----
mkdir -p -- "$(dirname -- "$OUT")"
rm -f -- "$OUT"
log "empacotando em $OUT"
ARCH=x86_64 "$TOOL" --no-appstream "$APPDIR" "$OUT" || die "appimagetool falhou"
[ -f "$OUT" ] || die "appimagetool nao gerou o arquivo"
chmod 755 "$OUT"

# -------------------------------------------------------------- verificações --
log "verificando artefato"
RUNTIME_VERSION=$("$OUT" --appimage-version 2>&1 | head -1) || die "AppImage nao executou --appimage-version"
log "runtime: $RUNTIME_VERSION"
OFFSET=$("$OUT" --appimage-offset 2>/dev/null) || die "AppImage nao respondeu --appimage-offset"
[ -n "$OFFSET" ] || die "offset squashfs vazio"
MAGIC=$(dd if="$OUT" bs=1 skip="$OFFSET" count=4 2>/dev/null | od -An -c | tr -d ' \n')
[ "$MAGIC" = 'hsqs' ] || die "assinatura squashfs ausente no offset $OFFSET (obtido: $MAGIC)"
log "payload squashfs no offset $OFFSET (assinatura hsqs ok)"

CHECK_DIR=$WORK_DIR/verify
rm -rf -- "$CHECK_DIR"; mkdir -p -- "$CHECK_DIR"
( cd -- "$CHECK_DIR" && "$OUT" --appimage-extract >/dev/null 2>&1 ) || die "falha ao extrair o AppImage gerado"
for f in AppRun usr/bin/mywebcam mywebcam.desktop mywebcam.png \
         usr/share/applications/mywebcam.desktop \
         usr/share/icons/hicolor/256x256/apps/mywebcam.png; do
    [ -e "$CHECK_DIR/squashfs-root/$f" ] || die "arquivo ausente no AppImage: $f"
done
PAYLOAD_SHA=$(sha256sum "$CHECK_DIR/squashfs-root/usr/bin/mywebcam" | cut -d' ' -f1)
[ "$PAYLOAD_SHA" = "$ELF_SHA" ] || die "binario dentro do AppImage difere do ELF de origem"
[ -x "$CHECK_DIR/squashfs-root/AppRun" ] || die "AppRun sem permissao de execucao dentro do AppImage"
log "payload confere com o ELF de origem (sha256 $PAYLOAD_SHA)"

OUT_SHA=$(sha256sum "$OUT" | cut -d' ' -f1)
OUT_SIZE=$(stat -c %s "$OUT")
log "OK: $OUT"
log "tamanho: $OUT_SIZE bytes"
log "sha256: $OUT_SHA"
cat <<EOF

Resumo
  ELF de origem : $ELF
  ELF sha256    : $ELF_SHA
  AppImage      : $OUT
  AppImage size : $OUT_SIZE bytes
  AppImage sha256: $OUT_SHA
  appimagetool  : ${APPIMAGETOOL_VERSION} (sha256 verificado)

Observações
  - Bibliotecas: o binário é ligado ao sistema (libc, libm, libgcc_s); GL/X11/xkb
    são carregados pelo sistema. Nada de driver é empacotado.
  - Requer glibc >= 2.39 (Linux Mint 22.x / Ubuntu 24.04 ou mais novo).
  - Configuração: mywebcam_settings.json é gravado ao lado deste arquivo .AppImage
    (AppRun exporta MYWEBCAM_PORTABLE_DIR); nada em ~/.config.
EOF
