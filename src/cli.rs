//! Interface de linha de comando do MyWebCam no Linux.
//!
//! Permite validar hardware e a camada V4L2 sem abrir janela (útil em SSH, CI e
//! sessões headless). Nenhum comando aqui inicia stream de vídeo: apenas o plano
//! de controle (`VIDIOC_G_CTRL` / `VIDIOC_S_CTRL`) é usado.
//!
//! Comandos:
//! * `--diagnose`: imprime câmeras, controles brutos do driver e mapeamento lógico;
//! * `--self-test-control`: ajuste real de brilho (±1 passo) e alternância com restauração
//!   dos modos automáticos de balanço de branco e exposição. Altera o hardware durante o teste
//!   e deve terminar normalmente — interrompê-lo no meio pode exigir restaurar à mão;
//! * `--version`, `--help`.

use crate::models::ControlCategory;
use crate::v4l2::V4l2Session;

/// Resultado do processamento dos argumentos de linha de comando.
pub enum CliOutcome {
    /// Nenhum comando reconhecido: seguir para a interface gráfica.
    NotRequested,
    /// Comando executado: encerrar o processo com o código informado.
    Exit(i32),
}

fn usage() -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "MyWebCam v{} (Linux/V4L2)\n\n",
        env!("CARGO_PKG_VERSION")
    ));
    out.push_str("Uso: mywebcam [opção]\n\n");
    out.push_str("Sem opções abre a interface gráfica.\n\n");
    out.push_str("Opções:\n");
    out.push_str(
        "  --diagnose           Lista câmeras, controles V4L2 e mapeamento lógico (sem abrir janela)\n",
    );
    out.push_str(
        "  --self-test-control  Ajusta o brilho em 1 passo e restaura; testa modos auto (WB/exposição).\n",
    );
    out.push_str(
        "                       Altera o hardware durante o teste: deixe o comando terminar.\n",
    );
    out.push_str(
        "                       Se for interrompido, restaure o brilho/WB/exposição manualmente.\n",
    );
    out.push_str("  --version            Mostra a versão\n");
    out.push_str("  --help               Mostra esta ajuda\n");
    out
}

/// Interpreta os argumentos; devolve `Exit` quando um comando foi executado.
pub fn handle_args() -> CliOutcome {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(command) = args.first() else {
        return CliOutcome::NotRequested;
    };

    match command.as_str() {
        "--diagnose" => CliOutcome::Exit(run_diagnose()),
        "--self-test-control" => CliOutcome::Exit(run_self_test()),
        "--version" | "-V" => {
            println!("MyWebCam v{} (linux)", env!("CARGO_PKG_VERSION"));
            CliOutcome::Exit(0)
        }
        "--help" | "-h" => {
            print!("{}", usage());
            CliOutcome::Exit(0)
        }
        other => {
            eprintln!("Opção desconhecida: {other}\n");
            eprint!("{}", usage());
            CliOutcome::Exit(2)
        }
    }
}

/// Código de saída do `--diagnose`: falha explícita quando não há câmera ou a abertura falha,
/// para que scripts/CI percebam o problema em vez de um "sucesso" vazio.
fn diagnose_exit_code(device_count: usize, open_error: Option<&str>) -> i32 {
    if device_count == 0 || open_error.is_some() {
        1
    } else {
        0
    }
}

fn run_diagnose() -> i32 {
    let mut session = V4l2Session::new();
    if session.devices.is_empty() {
        print!("{}", session.diagnose_report());
        println!("\nNenhuma câmera para inspecionar.");
        return diagnose_exit_code(0, None);
    }
    // Vincula a primeira câmera para reler o estado real dos controles e imprime um único
    // relatório (já com o estado lido do hardware aberto).
    session.bind_device(0);
    print!("{}", session.diagnose_report());
    let open_error = session.open_error.clone();
    if let Some(err) = open_error.as_deref() {
        eprintln!("\nFALHA ao abrir a câmera 0: {err}");
    } else {
        println!("\nDiagnóstico concluído (nenhum stream de vídeo foi iniciado).");
    }
    diagnose_exit_code(session.devices.len(), open_error.as_deref())
}

fn run_self_test() -> i32 {
    let mut session = V4l2Session::new();
    println!(
        "MyWebCam v{} — autoteste de controle (Linux/V4L2)",
        env!("CARGO_PKG_VERSION")
    );
    println!(
        "Perfil salvo em: {}\n",
        crate::settings::resolve_settings_path().display()
    );
    let (ok, log) = session.self_test_control();
    for line in &log {
        println!("{line}");
    }
    // Conferência final do estado dos controles após o teste.
    let props = session.read_all_properties();
    let summary: Vec<String> = props
        .iter()
        .filter(|p| {
            p.supported
                && ((p.category == ControlCategory::ProcAmp && (p.prop_id == 0 || p.prop_id == 7))
                    || (p.category == ControlCategory::CameraControl && p.prop_id == 4))
        })
        .map(|p| {
            format!(
                "{}={}{}",
                p.name_tech,
                p.value,
                if p.supports_auto() {
                    if p.is_auto() { " (auto)" } else { " (manual)" }
                } else {
                    ""
                }
            )
        })
        .collect();
    println!("\nEstado final: {}", summary.join(", "));
    if ok {
        println!("\nRESULTADO: PASS — hardware respondeu e foi restaurado ao estado original.");
        0
    } else {
        println!("\nRESULTADO: FAIL — veja as linhas FALHA acima.");
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Achado 4: --diagnose precisa sinalizar falha real no código de saída.
    #[test]
    fn diagnose_falha_sem_camera() {
        assert_eq!(diagnose_exit_code(0, None), 1);
    }

    #[test]
    fn diagnose_falha_quando_a_camera_nao_abre() {
        assert_eq!(
            diagnose_exit_code(2, Some("/dev/video0: Permission denied")),
            1
        );
    }

    #[test]
    fn diagnose_ok_com_camera_aberta() {
        assert_eq!(diagnose_exit_code(1, None), 0);
    }

    // Achado 5: a ajuda não pode prometer garantia de restauração que o programa não tem.
    #[test]
    fn ajuda_avisa_que_o_autoteste_mexe_no_hardware() {
        let help = usage();
        assert!(
            help.contains("Altera o hardware durante o teste"),
            "a ajuda deve avisar que o autoteste muda o hardware:\n{help}"
        );
        assert!(
            help.contains("interrompido"),
            "a ajuda deve explicar o que fazer se o autoteste for interrompido:\n{help}"
        );
        assert!(
            !help.contains("garantid"),
            "a ajuda não deve prometer garantia de restauração:\n{help}"
        );
    }
}
