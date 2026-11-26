<p align="center">
  <img src="assets/icon.png" alt="MyWebCam Logo" width="84" />
</p>

<h1 align="center">MyWebCam</h1>

<p align="center">
  <img src="https://img.shields.io/badge/Plataforma-Windows%2010%2F11-0078D6?logo=windows&logoColor=white" alt="Platform" />
  <img src="https://img.shields.io/badge/Linux-x86__64-FCC624?logo=linux&logoColor=black" alt="Linux x86_64" />
  <img src="https://img.shields.io/badge/Port%C3%A1til-Sem%20Instala%C3%A7%C3%A3o-10B981" alt="Portable" />
  <img src="https://img.shields.io/badge/Vers%C3%A3o-v1.0.0-3B82F6" alt="Version" />
  <img src="https://img.shields.io/badge/Rust-2024-DEA584?logo=rust&logoColor=white" alt="Rust" />
  <img src="https://img.shields.io/badge/Licen%C3%A7a-MIT-18181B" alt="License" />
</p>

> **Suas configurações de webcam sempre salvas e prontas para reuniões, lives e jogos — no OBS ou direto no navegador. Sem instalação: é só baixar e executar!**

O **MyWebCam** é um aplicativo **100% portátil (sem instalação)**, leve, gratuito e de código aberto, pensado para quem usa webcam ou câmera em **reuniões**, **streams** ou **para jogar**.

Quem usa webcam sabe o problema: toda vez que você reinicia o PC ou abre o **OBS Studio** ou o **navegador** (Google Meet, Zoom, Teams, Discord), as configurações de exposição, foco, balanço de branco e cor da câmera voltam ao padrão e você precisa reconfigurar tudo de novo.

Com o **MyWebCam**, suas configurações ficam **sempre salvas**. Se você mantém a iluminação do seu **setup gamer** ou escritório consistente, **basta abrir o executável** que todos os ajustes da sua câmera já são aplicados automaticamente — sem instalar nada e sem precisar refazer essa configuração no OBS!

---

## 🎯 Por que usar o MyWebCam?

- **Sem Instalação (É só executar!)**: Arquivo único e portátil (Windows: ~8 MB; Linux: ~12 MB). Não exige instalador nem cria serviços em segundo plano e pode ser guardado em qualquer pasta ou pendrive.
- **Abriu, está pronto**: Carrega e aplica automaticamente o perfil salvo da sua câmera assim que você executa o programa.
- **Perfeito para Setup Gamer e Home Office**: Mantendo a iluminação do seu ambiente, sua imagem fica sempre impecável sem precisar reconfigurar o OBS a cada live ou gravação.
- **Funciona com OBS, Navegador e Apps de Reunião ao mesmo tempo**: Como o MyWebCam ajusta a câmera diretamente no driver do sistema (sem "prender" o vídeo), você pode usá-lo junto com **OBS Studio, Chrome/Edge (Google Meet, StreamYard), Discord, Zoom ou Microsoft Teams**.
- **Ajuste Rápido de Temperatura de Cor**: Presets diretos com 1 clique (`Auto`, `3200K`, `4500K`, `5500K`, `6500K`).
- **Visual Corporativo e Minimalista**: Interface limpa em coluna única com dois estilos — **Escuro (Azul Aço)** e **Claro (Monocromático Estúdio)**.
- **Zero Bloatware**: Sem login, sem senha, sem licença paga e sem propagandas (*ads*).

---

## 📥 Como Baixar e Usar (Sem Instalação)

1. Acesse a página de **[Releases](https://github.com/gabrielsubtil/mywebcam/releases)** deste repositório.
2. Escolha seu sistema: **`MyWebCam-v1.0.0-windows-x64.exe`** (Windows) ou, no Linux, **`MyWebCam-v1.0.0-linux-x86_64`** (nativo) / **`MyWebCam-v1.0.0-linux-x86_64.AppImage`** (AppImage).
3. **É só executar!** No Windows, dê dois cliques no `.exe`. No Linux, marque **Permitir executar como programa** nas propriedades e abra o arquivo. Não existe instalador.
4. Escolha sua webcam no topo, ajuste a imagem do seu jeito e clique em **`Salvar`** *(um arquivo `mywebcam_settings.json` será salvo automaticamente na mesma pasta do executável)*.
5. **Pronto!** Nas próximas vezes, basta abrir o **MyWebCam** antes da sua reunião ou gameplay que todas as configurações da sua câmera já estarão prontas para usar.

---

### Linux: portátil, sem instalação

Há dois formatos Linux **x86_64**: executável nativo **ELF** e **AppImage**. Ambos são testados no **Linux Mint 22.3**, para Mint 22 / Ubuntu 24.04 ou sistemas compatíveis com **glibc ≥ 2.39**, com sessão X11/XWayland. Não exigem Rust, `v4l2-ctl` ou Flatpak para usar. O ELF não exige FUSE; o AppImage oferece `--appimage-extract-and-run` para execução sem FUSE. O AppImage não elimina o requisito de glibc e não é universal para distribuições antigas.

As configurações ficam ao lado do executável em `mywebcam_settings.json`. Para remover, apague os dois arquivos — sem desinstalador. Guarde-os em uma pasta com permissão de escrita e execução.

O backend **V4L2** controla a webcam sem iniciar captura de vídeo. Os controles disponíveis dependem do driver e do hardware; a exposição é exibida em milissegundos, não em EV, e o zoom usa as unidades do driver. Veja [uso, requisitos e diagnóstico no Linux](README-LINUX.md).

## 🎛️ Tudo o que você pode controlar

A lista abaixo descreve os controles do Windows; no Linux, são exibidos os equivalentes que o dispositivo realmente oferece.

### Imagem, Luz e Cor (`IAMVideoProcAmp`)
- **Temperatura de Cor (Balanço de Branco)**: `Auto`, `3200K`, `4500K`, `5500K`, `6500K` + ajuste fino em Kelvin
- **Brilho, Contraste, Saturação e Nitidez**
- **Matiz (Hue) e Gama**
- **Ganho (ISO)** e **Compensação de Contraluz**
- **Modo Colorido / Monocromático**
- **Frequência Anti-Flicker** (`Off`, `50 Hz`, `60 Hz` — elimina luzes piscando no vídeo)

### Óptica, Exposição, Foco e Enquadramento (`IAMCameraControl`)
- **Exposição** (com indicação real do obturador, ex.: `1/32s`, `1/64s`, ou modo `Auto`)
- **Foco Óptico** (`Auto` ou `Manual` para a câmera nunca desfocar durante a live ou reunião)
- **Compensação de Pouca Luz** (desative para manter taxa de quadros estável sem arrasto)
- **Zoom, Pan (Horizontal), Tilt (Vertical) e Roll (Rotação)** + botão **`Centralizar PTZ`**

---

## 🛠️ Informações Técnicas e Compilação (Para Desenvolvedores)

O **MyWebCam** foi desenvolvido em **Rust (Edição 2024)** com interface gráfica em **`eframe`/`egui`** e comunicação direta com **Windows DirectShow** (`IAMVideoProcAmp` e `IAMCameraControl`) ou **Linux V4L2** (ioctls nativos).

### Estrutura do Repositório

```text
mywebcam/
├── assets/
│   ├── icon.ico         # Ícone multi-resolução embutido no .exe Windows
│   ├── icon.png         # Logo oficial do projeto (256x256)
│   └── icon_64.rgba     # Ícone RGBA embutido na janela do aplicativo
├── src/
│   ├── main.rs          # Ponto de entrada, estado do app e interface minimalista
│   ├── directshow.rs    # Backend Windows COM/DirectShow
│   ├── v4l2.rs          # Backend Linux V4L2, sem utilitário externo
│   ├── cli.rs           # Diagnóstico e autoteste no Linux
│   ├── icons.rs         # Ícones vetoriais desenhados via Painter e toggle switch moderno
│   ├── models.rs        # Modelos de domínio e metadados das propriedades da câmera
│   ├── settings.rs      # Persistência portátil de perfis em mywebcam_settings.json
│   └── theme.rs         # Temas Escuro (Azul Aço) e Claro (Estúdio Monocromático)
├── build.rs             # Embute ícone oficial e metadados de versão no .exe Windows
├── Cargo.toml           # Manifesto Rust e otimizações de release
├── CHANGELOG.md         # Histórico de versões
├── PRD.md               # Documento de Requisitos do Produto
└── LICENSE              # Licença MIT
```

### Compilando a partir do código-fonte

Para Windows: Windows 10/11 (x64) e [Rust Toolchain](https://rustup.rs/).

```powershell
# Executar em modo de desenvolvimento
cargo run

# Gerar executável otimizado e portátil de produção
cargo build --release
```

No Windows, o binário será gerado em `target/release/mywebcam.exe`. No Linux, em `target/release/mywebcam`; veja [compilação no Linux](README-LINUX.md#compilar-a-partir-do-código-fonte).

---

## 📄 Licença e Autor

Distribuído sob a **Licença MIT**. Veja o arquivo [LICENSE](LICENSE) para mais detalhes.

Criado por **Gabriel Subtil** — [GitHub](https://github.com/gabrielsubtil) • Instagram: [@subtil](https://instagram.com/subtil)
