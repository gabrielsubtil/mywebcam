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

/// Resolve um caminho confiável para o arquivo de configurações.
///
/// Prioriza o mesmo diretório do executável (ideal para uso portátil). Caso o diretório
/// não possa ser determinado, recorre ao diretório de trabalho atual.
pub fn resolve_settings_path() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join(SETTINGS_FILENAME)))
        .unwrap_or_else(|| PathBuf::from(SETTINGS_FILENAME))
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
