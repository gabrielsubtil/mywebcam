/* Probe de empacotamento (NÃO faz parte do produto):
 * imprime o ambiente que o AppRun entrega ao binário, para provar que
 * MYWEBCAM_PORTABLE_DIR aponta para a pasta do arquivo .AppImage real.
 */
#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>

int main(int argc, char **argv) {
    const char *appimage = getenv("APPIMAGE");
    const char *portable = getenv("MYWEBCAM_PORTABLE_DIR");
    char resolved[4096] = "(unset)";

    printf("argv0=%s\n", argv[0]);
    printf("APPIMAGE=%s\n", appimage ? appimage : "(unset)");
    printf("MYWEBCAM_PORTABLE_DIR=%s\n", portable ? portable : "(unset)");
    if (portable && realpath(portable, resolved)) {
        printf("portable_dir_realpath=%s\n", resolved);
        printf("portable_dir_writable=%s\n", access(portable, W_OK) == 0 ? "yes" : "no");
        printf("settings_path=%s/mywebcam_settings.json\n", resolved);
    }
    printf("argc=%d\n", argc);
    for (int i = 1; i < argc; i++) printf("arg%d=%s\n", i, argv[i]);
    return 0;
}
