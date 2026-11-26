#!/bin/sh
# test-appimage.sh — smoke test de um AppImage do MyWebCam, isolado do desktop real.
#
# Verifica:
#   1. execução direta por FUSE           → --version e --diagnose
#   2. execução sem FUSE                  → --appimage-extract-and-run --version
#   3. caminho do perfil reportado        → deve ficar ao lado do .AppImage real
#   4. GUI em Xvfb :97 + xfwm4            → janela criada + screenshot (não toca no
#      desktop do usuário; o AppImage é copiado para um sandbox temporário)
#
# Uso: ./test-appimage.sh /caminho/MyWebCam.AppImage [--skip-gui]
set -eu

APPIMAGE=${1:-}
[ -n "$APPIMAGE" ] || { echo "uso: $0 <arquivo.AppImage> [--skip-gui]" >&2; exit 2; }
SKIP_GUI=''
[ "${2:-}" = '--skip-gui' ] && SKIP_GUI=1
[ -f "$APPIMAGE" ] || { echo "ERRO: AppImage nao encontrado: $APPIMAGE" >&2; exit 1; }
chmod +x -- "$APPIMAGE"

APPIMAGE=$(readlink -f -- "$APPIMAGE")
EXPECTED_DIR=$(dirname -- "$APPIMAGE")
FAIL=0
ok()   { printf '  [OK]   %s\n' "$*"; }
fail() { printf '  [FALHA] %s\n' "$*"; FAIL=1; }
step() { printf '\n== %s\n' "$*"; }

step "artefato"
printf '  arquivo : %s\n' "$APPIMAGE"
printf '  tamanho : %s bytes\n' "$(stat -c %s "$APPIMAGE")"
printf '  sha256  : %s\n' "$(sha256sum "$APPIMAGE" | cut -d' ' -f1)"
printf '  runtime : %s\n' "$("$APPIMAGE" --appimage-version 2>&1 | head -1)"

step "1) FUSE direto"
if OUT=$("$APPIMAGE" --version 2>&1); then
    printf '  versao: %s\n' "$OUT"
    case $OUT in MyWebCam*) ok "--version respondeu";; *) fail "versao inesperada";; esac
else
    fail "nao executou por FUSE (instale libfuse2 ou use --appimage-extract-and-run)"
fi

DIAG=$("$APPIMAGE" --diagnose 2>&1) && ok "--diagnose executou" || fail "--diagnose falhou"
printf '%s\n' "$DIAG" | grep -E '^(Plataforma|Perfil):|detectadas' | sed 's/^/  /'
PROFILE=$(printf '%s\n' "$DIAG" | sed -n 's/^Perfil: //p' | head -1)
if [ -n "$PROFILE" ]; then
    case $PROFILE in
        "$EXPECTED_DIR"/*) ok "perfil ao lado do AppImage: $PROFILE" ;;
        /tmp/.mount_*|/tmp/appimage_extracted_*)
            fail "perfil dentro da montagem temporaria (binario sem suporte a MYWEBCAM_PORTABLE_DIR): $PROFILE" ;;
        *) fail "perfil fora da pasta do AppImage: $PROFILE" ;;
    esac
fi

step "2) sem FUSE (--appimage-extract-and-run)"
if OUT=$("$APPIMAGE" --appimage-extract-and-run --version 2>&1); then
    printf '  versao: %s\n' "$OUT"
    ok "--appimage-extract-and-run respondeu"
else
    fail "--appimage-extract-and-run falhou"
fi

if [ -n "$SKIP_GUI" ]; then
    step "3) GUI"
    echo "  [PULADO] --skip-gui"
else
    step "3) GUI em Xvfb :97 + xfwm4 (isolado)"
    command -v Xvfb >/dev/null && command -v xfwm4 >/dev/null || {
        fail "Xvfb/xfwm4 ausentes"; exit $FAIL; }
    SANDBOX=$(mktemp -d "${TMPDIR:-/tmp}/mywebcam-gui.XXXXXX")
    XVFB_PID=''; WM_PID=''; APP_PID=''
    cleanup() {
        [ -n "$APP_PID" ] && kill "$APP_PID" 2>/dev/null || true
        [ -n "$WM_PID" ] && kill "$WM_PID" 2>/dev/null || true
        [ -n "$XVFB_PID" ] && kill "$XVFB_PID" 2>/dev/null || true
        rm -rf -- "$SANDBOX"
    }
    trap cleanup EXIT INT TERM
    cp -- "$APPIMAGE" "$SANDBOX/MyWebCam.AppImage"
    chmod 755 "$SANDBOX/MyWebCam.AppImage"
    Xvfb :97 -screen 0 1280x800x24 -nolisten tcp >"$SANDBOX/xvfb.log" 2>&1 &
    XVFB_PID=$!
    sleep 2
    DISPLAY=:97 xfwm4 --compositor=off >"$SANDBOX/xfwm4.log" 2>&1 &
    WM_PID=$!
    sleep 2
    DISPLAY=:97 "$SANDBOX/MyWebCam.AppImage" >"$SANDBOX/app.log" 2>&1 &
    APP_PID=$!
    sleep 10
    if kill -0 "$APP_PID" 2>/dev/null; then
        ok "processo GUI vivo apos 10 s"
    else
        fail "processo GUI terminou sozinho"
        tail -5 "$SANDBOX/app.log" | sed 's/^/    /'
    fi
    WINDOWS=$(DISPLAY=:97 wmctrl -l 2>/dev/null || true)
    if printf '%s' "$WINDOWS" | grep -qi 'webcam'; then
        ok "janela criada: $(printf '%s' "$WINDOWS" | grep -i webcam | tr -s ' ' | head -1)"
    else
        fail "nenhuma janela do MyWebCam no WM"
        printf '%s\n' "$WINDOWS" | sed 's/^/    /'
    fi
    SHOT=/tmp/mywebcam-appimage-gui-xvfb.png
    if command -v ffmpeg >/dev/null 2>&1; then
        if ffmpeg -loglevel error -f x11grab -video_size 1280x800 -i :97 -frames:v 1 -y "$SHOT"; then
            ok "screenshot: $SHOT ($(stat -c %s "$SHOT") bytes)"
        else
            fail "screenshot falhou"
        fi
    fi
    sleep 1
    kill "$APP_PID" 2>/dev/null || true; wait "$APP_PID" 2>/dev/null || true; APP_PID=''
    sleep 1
    if [ -f "$SANDBOX/mywebcam_settings.json" ]; then
        ok "settings gravado ao lado do AppImage no sandbox: $(head -c 120 "$SANDBOX/mywebcam_settings.json" | tr -d '\n')"
    else
        echo "  [nota] sandbox sem mywebcam_settings.json (esperado se nenhuma preferencia foi alterada)"
    fi
    if [ -f "$HOME/.config/mywebcam_settings.json" ] || [ -f "$HOME/.config/mywebcam/mywebcam_settings.json" ]; then
        fail "gravou configuracao em ~/.config (nao deveria)"
    else
        ok "nada em ~/.config"
    fi
fi

step "resultado"
if [ "$FAIL" -eq 0 ]; then echo "  TODOS OS CHECKS PASSARAM"; else echo "  HOUVE FALHAS"; fi
exit "$FAIL"
