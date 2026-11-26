# PRD - Documento de Requisitos do Produto: MyWebCam

## 1. Visão Geral do Produto

O **MyWebCam** é um aplicativo pensado para pessoas que gostam de usar câmeras para **reuniões** ou **para jogar e fazer lives**. Com ele, as configurações da câmera ficam **sempre salvas**, sendo perfeito para usar em conjunto com o **OBS Studio** ou **diretamente no navegador** (Google Meet, Discord, StreamYard, etc.) e aplicativos de videoconferência (Zoom, Teams).

Basta abrir o aplicativo que todas as configurações da sua webcam ou câmera já estarão prontas para uso. Se você mantém a iluminação do seu **setup gamer** ou escritório padronizada, a imagem fica sempre perfeita sem precisar refazer manualmente as configurações da webcam no OBS a cada sessão.

Construído de forma nativa para Windows em **Rust** utilizando **`eframe`/`egui`**, o MyWebCam atua diretamente no hardware via **DirectShow**:
- **Totalmente Funcional**: Aplica alterações instantaneamente no hardware da webcam.
- **Perfis por Câmera**: Salva e restaura automaticamente as configurações de cada dispositivo em `mywebcam_settings.json`.
- **Livre de Bloqueios**: Sem licenças, sem login, sem senhas, sem anúncios (*ads*) e sem telemetria.
- **Uso Concorrente sem Conflito**: Não trava o stream de vídeo, permitindo uso simultâneo com **OBS Studio, Zoom, Google Meet, Microsoft Teams e Discord**.
- **Interface em Coluna Única**: Layout vertical moderno (`560×760`), limpo e direto, com temas **Claro ☀** e **Escuro 🌙**.

---

## 2. Stack Tecnológica

| Camada | Tecnologia | Descrição |
| :--- | :--- | :--- |
| **Linguagem** | Rust (Edição 2024) | Alta performance, segurança de memória e executável nativo único. |
| **Interface Gráfica** | `eframe` / `egui` (v0.37.0) | GUI em modo imediato, leve e responsiva. |
| **Comunicação com Hardware** | Windows API / DirectShow (`windows` v0.62.2) | Acesso direto às interfaces COM `IAMVideoProcAmp` e `IAMCameraControl`. |
| **Persistência** | `serde` + `serde_json` | Serialização dos perfis por câmera e preferência de tema em JSON. |

---

## 3. Arquitetura e Estrutura do Projeto

```text
mywebcam/
├── assets/
│   ├── icon.ico         # Ícone corporativo multi-resolução do executável Windows
│   ├── icon.png         # Logo do projeto (256x256)
│   └── icon_64.rgba     # Ícone RGBA embutido na janela do aplicativo
├── src/
│   ├── main.rs          # Ponto de entrada, ciclo de vida da UI e aplicação MyWebCamApp
│   ├── directshow.rs    # Sessão COM/DirectShow (enumeração, leitura, escrita e Drop seguro)
│   ├── icons.rs         # Ícones vetoriais minimalistas (egui::Painter) e toggle switch
│   ├── models.rs        # Modelos de domínio, flags DirectShow e metadados de propriedades
│   ├── settings.rs      # Persistência local de perfis por câmera e resolução de caminho
│   └── theme.rs         # Modo Escuro (Azul Aço corporativo) e Claro (Monocromático Estúdio)
├── dist/
│   └── MyWebCam-v1.0.0-windows-x64.exe  # Padrão de artefato distribuível (ignorado pelo Git)
├── build.rs             # Embute ícone oficial e metadados de versão no binário Windows
├── Cargo.toml           # Manifesto Rust e otimizações de release
├── Cargo.lock           # Lockfile determinístico de dependências
├── LICENSE              # Licença MIT — Gabriel Subtil (@subtil)
├── README.md            # Documentação principal do repositório
├── CHANGELOG.md         # Histórico de versões e mudanças
├── PRD.md               # Este Documento de Requisitos do Produto
└── .gitignore           # Regras de exclusão para GitHub
```

---

## 4. Funcionalidades

### 4.1 Controle Direto de Hardware (DirectShow)
- **Imagem, Luz e Cor (`IAMVideoProcAmp`)**: Brilho, Contraste, Matiz, Saturação, Nitidez, Gama, Modo Colorido, Balanço de Branco, Compensação de Contraluz, Ganho (ISO), Frequência Anti-Flicker (`Desativado`, `50 Hz`, `60 Hz`) e propriedades estendidas.
- **Ajuste Rápido de Balanço de Branco**: Atalhos integrados para `Auto`, `3200K`, `4500K`, `5500K` e `6500K`.
- **Óptica, Exposição, Foco e PTZ (`IAMCameraControl`)**: Zoom, Foco Óptico, Exposição (EV e fração de segundo), Íris, Pan, Tilt, Roll, Compensação de Pouca Luz e botão `🎯 Centralizar PTZ`.

### 4.2 Perfis por Câmera e Persistência
- **Salvamento (`💾 Salvar`)**: Persiste os valores e flags (`Auto`/`Manual`) das propriedades suportadas da câmera ativa em `mywebcam_settings.json` (ao lado do executável).
- **Restauração Automática**: Ao abrir o aplicativo ou alternar entre câmeras, o último dispositivo e seu perfil salvo são carregados e aplicados automaticamente no hardware.
- **Restauração de Padrões**: Botão individual `↺` por propriedade modificada e botão global `↺ Padrões` para retornar aos valores de fábrica.

### 4.3 Interface e Usabilidade
- **Cabeçalho**: Badge `🎥 MyWebCam`, seletor de dispositivos e botão `🔄` para recarregar câmeras conectadas.
- **Rodapé**: Indicador de status em tempo real, opção `Ocultas` (exibir propriedades não suportadas), `↺ Padrões`, `💾 Salvar` e seletor de tema `☀ Claro` / `🌙 Escuro`.

---

## 5. Requisitos Não Funcionais

- **Inicialização**: < 500 ms em Windows 10/11.
- **Consumo de Memória**: < 30 MB de RAM.
- **CPU em Repouso**: ~0% (renderização sob demanda).
- **Privacidade**: 100% offline, sem coleta de dados ou chamadas de rede.

---

## 6. Padrão de Versionamento e Distribuição (Releases)

- **Versionamento**: Segue *Semantic Versioning* (`vMAJOR.MINOR.PATCH`).
- **Nomenclatura Oficial de Artefatos (Releases / `dist/`)**:
  - Padrão obrigatório: `MyWebCam-v<versão>-windows-x64`
  - Exemplos: `MyWebCam-v1.0.0-windows-x64.exe` (executável portátil) e/ou `MyWebCam-v1.0.0-windows-x64.zip` (pacote compactado para GitHub Releases).

