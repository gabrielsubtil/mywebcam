//! Persistência local das configurações de tema e perfis por câmera em formato JSON.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::models::ControlCategory;

/// Nome padrão do arquivo de configurações salvo pelo MyWebCam.
const SETTINGS_FILENAME: &str = "mywebcam_settings.json";

/// Estrutura raiz do arquivo JSON que armazena preferências globais e perfis por câmera.
#[derive(Serialize, Deserialize, Default)]
pub struct SavedSettingsFile {
    /// Nome amigável da última câmera selecionada pelo usuário.
    pub last_camera_name: Option<String>,
    /// Preferência de tema (`true` = escuro, `false` = claro).
    pub dark_mode: Option<bool>,
    /// Mapa de perfis salvos indexado pelo nome amigável da câmera.
    pub cameras: HashMap<String, Vec<SavedPropValue>>,
}

/// Valor persistido de uma propriedade individual dentro do perfil de uma câmera.
#[derive(Clone, Serialize, Deserialize)]
pub struct SavedPropValue {
    pub category: ControlCategory,
    pub prop_id: i32,
    pub value: i32,
    pub flags: i32,
}

fn settings_path_for(exe: Option<&Path>, portable_dir: Option<&Path>) -> PathBuf {
    if let Some(dir) = portable_dir.filter(|dir| dir.is_absolute()) {
        return dir.join(SETTINGS_FILENAME);
    }
    exe.and_then(|exe| exe.parent().map(|dir| dir.join(SETTINGS_FILENAME)))
        .unwrap_or_else(|| PathBuf::from(SETTINGS_FILENAME))
}

/// No AppImage, o AppRun fornece a pasta do arquivo portátil real, fora do mount.
/// No executável nativo e no Windows, mantém o arquivo ao lado do executável.
pub fn resolve_settings_path() -> PathBuf {
    #[cfg(target_os = "linux")]
    let portable_dir = std::env::var_os("MYWEBCAM_PORTABLE_DIR").map(PathBuf::from);
    #[cfg(not(target_os = "linux"))]
    let portable_dir: Option<PathBuf> = None;
    settings_path_for(
        std::env::current_exe().ok().as_deref(),
        portable_dir.as_deref(),
    )
}

/// Carrega o arquivo de configurações do disco, retornando o estado padrão caso não exista ou seja inválido.
pub fn load_settings(path: &Path) -> SavedSettingsFile {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|content| serde_json::from_str(&content).ok())
        .unwrap_or_default()
}

/// Grava as configurações atuais no disco em JSON formatado.
pub fn save_settings(path: &Path, settings: &SavedSettingsFile) -> Result<(), String> {
    let json = serde_json::to_string_pretty(settings)
        .map_err(|e| format!("Falha ao serializar configurações: {e}"))?;
    std::fs::write(path, json).map_err(|e| format!("Falha ao gravar arquivo de perfil: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_profile_stays_next_to_executable() {
        assert_eq!(
            settings_path_for(Some(Path::new("/home/user/mywebcam")), None),
            PathBuf::from("/home/user/mywebcam_settings.json")
        );
    }

    #[test]
    fn relative_portable_directory_is_ignored() {
        assert_eq!(
            settings_path_for(
                Some(Path::new("/home/user/mywebcam")),
                Some(Path::new("relative"))
            ),
            PathBuf::from("/home/user/mywebcam_settings.json")
        );
    }

    // MYWEBCAM_PORTABLE_DIR é lido apenas no Linux e exige caminho absoluto no
    // sentido POSIX; no Windows esse caminho não é absoluto, então o teste não se aplica.
    #[cfg(target_os = "linux")]
    #[test]
    fn appimage_profile_stays_next_to_portable_file() {
        assert_eq!(
            settings_path_for(
                Some(Path::new("/tmp/.mount_test/usr/bin/mywebcam")),
                Some(Path::new("/home/user/Meus apps"))
            ),
            PathBuf::from("/home/user/Meus apps/mywebcam_settings.json")
        );
    }
}
