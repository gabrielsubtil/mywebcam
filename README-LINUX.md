# MyWebCam — versão Linux portátil (V4L2)

Executável único, sem instalação, sem serviço, sem autostart. O programa só controla os
parâmetros da webcam (brilho, contraste, exposição, balanço de branco etc.) pelo plano de
controle do V4L2 — **ele não abre stream de vídeo** e pode rodar ao mesmo tempo que OBS,
Zoom, Meet ou o navegador.

## Como usar

1. Copie o arquivo `MyWebCam-v1.0.0-linux-x86_64` para onde quiser (por exemplo `~/Downloads`
   ou um pendrive).
2. Dê permissão de execução:
   ```bash
   chmod +x MyWebCam-v1.0.0-linux-x86_64
   ```
3. Execute com dois cliques no gerenciador de arquivos (Linux Mint: clique com o botão direito →
   "Propriedades" → aba "Permissões" → marcar "Permitir executar o arquivo como um programa")
   ou pelo terminal:
   ```bash
   ./MyWebCam-v1.0.0-linux-x86_64
   ```

O perfil (`mywebcam_settings.json`) é criado **na mesma pasta do executável**, não em `~/.config`.
Para apagar tudo, basta remover o executável e esse JSON.

## Acesso à câmera (permissão)

Se aparecer erro de permissão ao abrir `/dev/video*`, adicione seu usuário ao grupo `video`:

```bash
sudo usermod -aG video "$USER"
```

Depois saia e entre na sessão novamente. Não é necessário instalar nada: o programa fala
direto com o driver por ioctls `VIDIOC_*`.

## Opções de linha de comando (diagnóstico)

```bash
./MyWebCam-v1.0.0-linux-x86_64 --diagnose           # lista câmeras, controles brutos e mapeamento
./MyWebCam-v1.0.0-linux-x86_64 --self-test-control  # ajusta brilho em 1 passo e restaura; testa modos auto
./MyWebCam-v1.0.0-linux-x86_64 --version
./MyWebCam-v1.0.0-linux-x86_64 --help
```

Nenhum desses comandos inicia captura de vídeo.

`--diagnose` não altera nada no hardware e devolve código de saída `1` quando não há câmera
de captura ou quando o dispositivo não abre (permissão, ocupado, desconectado).

**Atenção ao `--self-test-control`:** ele muda de verdade o hardware por alguns instantes
(brilho, modo de balanço de branco e de exposição) e restaura o estado original antes de
terminar. Deixe o comando terminar normalmente. Se ele for interrompido no meio (Ctrl+C,
queda de energia, `kill -9`, desconexão da webcam), a restauração não acontece e pode ser
necessário ajustar o brilho/WB/exposição à mão — em outro app ou abrindo o MyWebCam. Não
existe garantia contra interrupção abrupta: nenhum programa consegue tratar `SIGKILL`.
O autoteste nunca roda automaticamente; só quando esse argumento é passado.

## Diferenças honestas em relação à versão Windows

| Controle | Windows (DirectShow) | Linux (V4L2) |
|---|---|---|
| Exposição | valores EV (`-5 (1/32s)`) | `exposure_time_absolute` em unidades de 100 µs (`10`–`2047`), exibido em ms/µs |
| Modo automático de exposição | flag Auto/Manual | menu `auto_exposure`: 1 = Manual, 3 = Aperture Priority (o item escolhido é o padrão do driver) |
| Balanço de branco automático | flag Auto/Manual | controle booleano `white_balance_automatic` (0 = manual, 1 = auto) |
| Zoom | porcentagem | unidades do driver (sem porcentagem — o V4L2 não define escala) |
| Balanço de branco em Kelvin | 2000–6500 K | faixa real do driver (nesta webcam: 2800–6500 K) |
| Controles ausentes | lista cinza | lista "N/D" e **nunca** aplicação falsa de valor |
| Sem câmera | modo demonstração | mensagem de erro explícita (nada é simulado) |
| Perfis | nome amigável do DirectShow | chave `linux:<by-id>` — perfis do Windows nunca são aplicados |

Todo valor é relido do hardware após a escrita; se o driver recusar ou devolver outro valor,
a barra de status mostra o erro em vez de fingir sucesso.

## Requisitos mínimos

* Linux **x86_64** com **glibc ≥ 2.39** — ou seja Ubuntu 24.04+ / Linux Mint 22+. Compilado e
  testado em Linux Mint 22.3 (glibc 2.39). **Não** roda em Mint 21/Ubuntu 22.04 (glibc 2.35),
  porque o binário foi linkado contra a glibc do Mint 22.3.
* Servidor gráfico X11 ou XWayland (bibliotecas padrão de qualquer desktop). Não requer
  `v4l-utils`, `v4l2-ctl`, Python, Java, Flatpak, FUSE nem AppImage.
* Kernel com `uvcvideo` (webcams USB UVC) ou driver V4L2 equivalente.

Dependências dinâmicas reais (medido com `ldd`): apenas `libc.so.6`, `libm.so.6` e
`libgcc_s.so.1` além do loader — nenhuma biblioteca de câmera, GUI ou toolkit extra.

Verificação de dependências:

```bash
ldd MyWebCam-v1.0.0-linux-x86_64
```

## Compilar a partir do código-fonte

```bash
cargo build --release --jobs 2      # binário em target/release/mywebcam
cargo test                          # testes da camada V4L2 (ioctls, CIDs, modos, menus)
```

## Licença

MIT — Copyright (c) 2026 Gabriel Subtil (@subtil).
