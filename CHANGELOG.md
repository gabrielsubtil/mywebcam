# Changelog

Todas as mudanças notáveis do projeto **MyWebCam** serão documentadas neste arquivo.

O formato segue as diretrizes de [Keep a Changelog](https://keepachangelog.com/pt-BR/1.1.0/) e o versionamento segue [Semantic Versioning](https://semver.org/lang/pt-BR/).

---

## [Não lançado]

### Adicionado
- Suporte Linux x86_64 com backend V4L2 nativo, preservando o backend Windows DirectShow.
- Executável portátil Linux, sem instalador, serviço ou autostart; perfis ao lado do executável.
- Exposição em unidades V4L2, identidade de câmera separada dos perfis Windows e erros explícitos quando não há câmera.
- Diagnóstico e autoteste por linha de comando no Linux, testes unitários e guia README-LINUX.md.
- Compilação Linux testada em Mint 22.3; requer glibc ≥ 2.39 e X11/XWayland.

## [1.0.0] - 2026-11-26

### Adicionado
- Primeira versão estável e open-source (Licença MIT) do **MyWebCam**.
- Estrutura modular em Rust (`src/main.rs`, `src/directshow.rs`, `src/icons.rs`, `src/models.rs`, `src/settings.rs`, `src/theme.rs`).
- Ícone oficial corporativo (`assets/icon.ico` + `assets/icon_64.rgba`) embutido na janela e no executável Windows junto com metadados de versão via `build.rs` (`winresource`).
- Layout minimalista corporativo sem emojis, utilizando ícones vetoriais desenhados via `egui::Painter`, controles segmentados (*segmented controls*), toggle switches animados e divisores finos.
- Temas refinados: **Escuro** (grafite neutro + Azul Aço corporativo) e **Claro** (monocromático grafite/branco estilo estúdio), com persistência automática.
- Controle completo de propriedades **Imagem, Luz e Cor** via `IAMVideoProcAmp` (Brilho, Contraste, Matiz, Saturação, Nitidez, Gama, Modo Colorido, Balanço de Branco, Contraluz, Ganho/ISO e Anti-Flicker 50Hz/60Hz).
- Controle completo de **Óptica, Exposição, Foco e PTZ** via `IAMCameraControl` (Zoom, Foco Óptico, Exposição em EV/fração de segundo, Íris, Pan, Tilt, Roll, Compensação de Pouca Luz e botão `Centralizar PTZ`).
- Linha dedicada de ajuste rápido de **Balanço de Branco** (`Auto`, `3200K`, `4500K`, `5500K`, `6500K`).
- Sistema de **perfis por câmera** com restauração automática da última câmera utilizada e dos seus parâmetros salvos em `mywebcam_settings.json`.
- Alternância de temas **Claro ☀** e **Escuro 🌙** com persistência automática.
- Perfil `[profile.release]` otimizado (`opt-level = "s"`, `lto = true`, `strip = true`, `panic = "abort"`).
- Documentação completa para repositório open-source (`README.md`, `LICENSE`, `PRD.md`, `CHANGELOG.md` e `.gitignore`).

### Corrigido
- **Restauração de perfis salvos**: Perfis gravados em `mywebcam_settings.json` agora são efetivamente reaplicados no hardware ao iniciar o aplicativo ou trocar de câmera.
- **Resolução do arquivo de configuração**: O caminho de `mywebcam_settings.json` agora é resolvido relativo ao diretório do executável (uso portátil), evitando falhas ao abrir o programa por atalhos.
- **Ciclo de vida COM**: Implementado `Drop` em `DirectShowSession` para liberar corretamente todas as interfaces COM antes de invocar `CoUninitialize`.
- **Feedback de erros**: Falhas ao salvar configurações ou aplicar ajustes no driver agora exibem alerta visual claro na barra de status.

### Removido
- Dependência desnecessária `image` e código residual de captura automática de screenshots.
- Código morto não utilizado (`ControlCategory::VideoControl` e `IAMVideoControl`).
- Arquivos temporários, rascunhos e logs de desenvolvimento.
