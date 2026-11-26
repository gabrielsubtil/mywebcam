# MyWebCam — AppImage (Linux x86_64)

Empacotamento do binário Linux do MyWebCam v1.0.0 como **AppImage type 2**, ao lado
do ELF portátil. Nada é instalado no sistema: nem runtime Python, nem `v4l2-ctl`,
nem ferramentas de build no host do usuário.

## Arquivos

| Arquivo | Função |
| --- | --- |
| `scripts/build-appimage.sh` | gera o `.AppImage` a partir de um ELF, de forma reproduzível |
| `scripts/test-appimage.sh` | smoke test do artefato (FUSE, sem FUSE, perfil, GUI em Xvfb) |
| `scripts/AppRun` | entrada do AppImage; resolve o binário e exporta `MYWEBCAM_PORTABLE_DIR` |
| `scripts/mywebcam.desktop` | desktop entry usado na raiz do AppDir e em `usr/share/applications` |
| `scripts/probe_portable_env.c` | sonda auxiliar de teste (não vai para o AppImage do produto) |

O ícone vem de `assets/icon.png` (256×256).

## Como gerar

```sh
# ELF e saída padrão (~/Downloads/MyWebCam-v1.0.0-linux-x86_64[.AppImage])
./scripts/build-appimage.sh

# exigindo o ELF exato e escolhendo a saída
./scripts/build-appimage.sh \
    --elf "$HOME/Downloads/MyWebCam-v1.0.0-linux-x86_64" \
    --out "$HOME/Downloads/MyWebCam-v1.0.0-linux-x86_64.AppImage" \
    --expect-elf-sha256 <sha256 do ELF>
```

O script:

1. valida que o ELF existe, é executável e é `ELF 64-bit x86-64`;
2. baixa o **appimagetool 1.9.1** do release oficial (`AppImage/appimagetool`) para
   `~/.cache/mywebcam-appimage` e **recusa** qualquer arquivo cujo sha256 não seja
   `ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0`;
3. executa o appimagetool pela árvore extraída (`--appimage-extract`), portanto
   **não exige FUSE** para empacotar;
4. monta o AppDir (`AppRun`, `mywebcam.desktop`, `mywebcam.png`, `.DirIcon`,
   `usr/bin/mywebcam`, `usr/share/{applications,icons/hicolor/256x256/apps,doc}`);
5. normaliza timestamps com `SOURCE_DATE_EPOCH` (padrão `1700000000`), o que torna
   a saída **byte-a-byte reprodutível**;
6. verifica o resultado: runtime responde `--appimage-version`, assinatura squashfs
   `hsqs` no offset informado por `--appimage-offset`, extração do AppImage gerado e
   comparação do sha256 do binário interno com o ELF de origem;
7. imprime tamanho e sha256 do artefato.

## Persistência de configuração (importante)

O binário fica em `usr/bin/mywebcam` dentro de uma montagem temporária. Se a
configuração fosse resolvida por `current_exe()`, o `mywebcam_settings.json` cairia
em `/tmp/.mount_*/usr/bin/` e se perderia a cada execução.

O contrato implementado é:

- `scripts/AppRun` exporta **`MYWEBCAM_PORTABLE_DIR`** com a pasta do **arquivo
  `.AppImage` real** (`dirname` de `$APPIMAGE` após `readlink -f`);
- `src/settings.rs` usa esse diretório **apenas se for absoluto** e apenas no Linux;
  caso contrário mantém a regra `current_exe()` (ELF nativo, Windows);
- resultado: `mywebcam_settings.json` fica **ao lado do `.AppImage`**, nunca dentro
  da montagem e nunca em `~/.config`.

Comportamento do `AppRun` por modo de execução:

| Modo | `APPIMAGE` | `MYWEBCAM_PORTABLE_DIR` |
| --- | --- | --- |
| FUSE direto (`./app.AppImage`) | definido pelo runtime | pasta do `.AppImage` |
| `--appimage-extract-and-run` | definido pelo runtime | pasta do `.AppImage` |
| link simbólico em outra pasta | caminho real | pasta do arquivo real |
| árvore extraída à mão (`./AppRun`) | não definido | pasta acima do AppDir extraído |

Se a pasta não puder ser determinada (por exemplo execução dentro da montagem sem
`APPIMAGE`), o AppRun **não** exporta a variável, avisa em stderr e o binário cai na
regra `current_exe()`.

## Requisitos e limitações

- **glibc ≥ 2.39** (Linux Mint 22.x / Ubuntu 24.04 ou mais novo). O AppImage não
  contorna isso: o binário é ligado ao sistema.
- Bibliotecas **não** empacotadas: `ldd` mostra apenas `libc`, `libm`, `libgcc_s`;
  GL/X11/xkb são carregados do sistema em tempo de execução, de propósito, para
  usar o driver da máquina. Nenhuma biblioteca de driver é embutida.
- A execução direta precisa de acesso a FUSE. O runtime incluído foi testado com
  `/dev/fuse` e `fusermount3` no Mint 22.3. Sem FUSE, use
  `--appimage-extract-and-run` (extrai temporariamente, sem instalar).
- Não há auto-update/zsync nem chave de assinatura — o `.AppImage` é entregue com
  sha256 publicado.
- Testado em Linux Mint 22.3 x86_64 (kernel 7.0.0-42, glibc 2.39) sob Xvfb + xfwm4,
  não em outras distribuições.

## Verificação

```sh
./scripts/test-appimage.sh ~/Downloads/MyWebCam-v1.0.0-linux-x86_64.AppImage
```

O teste cobre: `--version` por FUSE, `--diagnose`, `--appimage-extract-and-run`,
o caminho do perfil reportado por `--diagnose` (deve estar ao lado do `.AppImage`) e
a GUI em `Xvfb :97` + `xfwm4` com screenshot em `/tmp/mywebcam-appimage-gui-xvfb.png`,
usando uma **cópia em sandbox** do artefato (o desktop do usuário não é tocado).

## Instalação / remoção

- Usar: `chmod +x MyWebCam-v1.0.0-linux-x86_64.AppImage && ./MyWebCam-v1.0.0-linux-x86_64.AppImage`
- O runtime embarcado (`type2-runtime commit fedfad5`) **não** oferece
  `--appimage-integrate`; para entrada no menu, o usuário cria o `.desktop` do
  usuário apontando `Exec=` para o caminho do `.AppImage` (opcional, nada em nível
  de sistema).
- Remover: apagar o `.AppImage` e o `mywebcam_settings.json` ao lado dele.
