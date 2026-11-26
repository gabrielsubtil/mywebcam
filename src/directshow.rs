//! Camada de interoperabilidade COM/DirectShow para enumeração e controle de webcams no Windows.

use windows::Win32::Media::DirectShow::*;
use windows::Win32::System::Com::StructuredStorage::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Variant::*;
use windows::core::*;

use crate::models::{
    CameraDeviceInfo, CameraProperty, ControlCategory, FLAG_AUTO, FLAG_MANUAL, cam_ctrl_metadata,
    proc_amp_metadata,
};

/// CLSID padrão do Windows para o enumerador de dispositivos do sistema (`CLSID_SystemDeviceEnum`).
const CLSID_SYSTEM_DEVICE_ENUM: GUID = GUID::from_u128(0x62BE5D10_60EB_11D0_BD3B_00A0C911CE86);

/// Categoria DirectShow para dispositivos de captura de vídeo (`CLSID_VideoInputDeviceCategory`).
const CLSID_VIDEO_INPUT_DEVICE_CATEGORY: GUID =
    GUID::from_u128(0x860BB310_5D01_11D0_BD3B_00A0C911CE86);

/// Quantidade máxima de IDs sondados por interface DirectShow (padrão + estendidos).
const MAX_PROBED_PROPERTY_ID: i32 = 24;

/// Gerencia a sessão COM/DirectShow, os dispositivos detectados e as interfaces ativas da câmera selecionada.
pub struct DirectShowSession {
    pub devices: Vec<CameraDeviceInfo>,
    monikers: Vec<IMoniker>,
    active_filter: Option<IBaseFilter>,
    active_proc_amp: Option<IAMVideoProcAmp>,
    active_cam_ctrl: Option<IAMCameraControl>,
    /// Indica se esta instância inicializou o apartamento COM e deve chamar `CoUninitialize` no `Drop`.
    com_initialized: bool,
}

impl DirectShowSession {
    /// Inicializa o subsistema COM (STA) e realiza a varredura inicial das webcams conectadas.
    pub fn new() -> Self {
        // SAFETY: `CoInitializeEx` é seguro para inicializar o apartamento COM da thread atual.
        // Só marcamos `com_initialized = true` quando a chamada retorna sucesso (S_OK ou S_FALSE),
        // garantindo o pareamento correto com `CoUninitialize` no `Drop`.
        let com_initialized = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok() };

        let mut session = Self {
            devices: Vec::new(),
            monikers: Vec::new(),
            active_filter: None,
            active_proc_amp: None,
            active_cam_ctrl: None,
            com_initialized,
        };
        session.refresh_devices();
        session
    }

    /// Re-enumera todos os dispositivos de entrada de vídeo conectados ao Windows via DirectShow.
    pub fn refresh_devices(&mut self) {
        self.devices.clear();
        self.monikers.clear();
        self.active_filter = None;
        self.active_proc_amp = None;
        self.active_cam_ctrl = None;

        // SAFETY: Chamadas padrão às interfaces COM do DirectShow com gerenciamento automático
        // de contagem de referências fornecido pela crate `windows`.
        unsafe {
            let Ok(dev_enum) = CoCreateInstance::<_, ICreateDevEnum>(
                &CLSID_SYSTEM_DEVICE_ENUM,
                None,
                CLSCTX_INPROC_SERVER,
            ) else {
                return;
            };

            let mut enum_monikers: Option<IEnumMoniker> = None;
            if dev_enum
                .CreateClassEnumerator(&CLSID_VIDEO_INPUT_DEVICE_CATEGORY, &mut enum_monikers, 0)
                .is_err()
            {
                return;
            }
            let Some(enum_monikers) = enum_monikers else {
                return;
            };

            let mut monikers = [None; 1];
            let mut fetched = 0;
            let mut idx = 0;

            while enum_monikers
                .Next(&mut monikers, Some(&mut fetched))
                .is_ok()
                && fetched > 0
            {
                if let Some(moniker) = monikers[0].take() {
                    let mut friendly_name = format!("Câmera #{}", idx + 1);

                    // Lê o nome amigável do dispositivo a partir do `IPropertyBag`.
                    if let Ok(bag) = moniker.BindToStorage::<_, _, IPropertyBag>(None, None) {
                        let mut var = VARIANT::default();
                        if bag.Read(w!("FriendlyName"), &mut var, None).is_ok() {
                            let name = var.to_string();
                            if !name.trim().is_empty() {
                                friendly_name = name.trim().to_string();
                            }
                            let _ = VariantClear(&mut var);
                        }
                    }

                    let mut has_proc_amp = false;
                    let mut has_cam_ctrl = false;
                    let mut supported_count = 0;

                    // Sonda quantas propriedades de imagem e óptica o driver realmente expõe.
                    if let Ok(filter) = moniker.BindToObject::<_, _, IBaseFilter>(None, None) {
                        if let Ok(pa) = filter.cast::<IAMVideoProcAmp>() {
                            for id in 0..MAX_PROBED_PROPERTY_ID {
                                let (mut min, mut max, mut step, mut def, mut caps) =
                                    (0, 0, 0, 0, 0);
                                if pa
                                    .GetRange(
                                        id, &mut min, &mut max, &mut step, &mut def, &mut caps,
                                    )
                                    .is_ok()
                                {
                                    has_proc_amp = true;
                                    supported_count += 1;
                                }
                            }
                        }
                        if let Ok(cc) = filter.cast::<IAMCameraControl>() {
                            for id in 0..MAX_PROBED_PROPERTY_ID {
                                let (mut min, mut max, mut step, mut def, mut caps) =
                                    (0, 0, 0, 0, 0);
                                if cc
                                    .GetRange(
                                        id, &mut min, &mut max, &mut step, &mut def, &mut caps,
                                    )
                                    .is_ok()
                                {
                                    has_cam_ctrl = true;
                                    supported_count += 1;
                                }
                            }
                        }
                    }

                    self.devices.push(CameraDeviceInfo {
                        index: idx,
                        friendly_name,
                        has_proc_amp,
                        has_cam_ctrl,
                        supported_count,
                    });
                    self.monikers.push(moniker);
                    idx += 1;
                }
            }
        }
    }

    /// Vincula o filtro DirectShow do dispositivo selecionado e lê todas as suas propriedades atuais.
    pub fn bind_device(&mut self, index: usize) -> Vec<CameraProperty> {
        self.active_filter = None;
        self.active_proc_amp = None;
        self.active_cam_ctrl = None;

        if let Some(moniker) = self.monikers.get(index) {
            // SAFETY: Vincula o moniker ao `IBaseFilter` sem iniciar captura de mídia,
            // preservando o acesso concorrente para OBS, Zoom, Teams e outros aplicativos.
            unsafe {
                if let Ok(filter) = moniker.BindToObject::<_, _, IBaseFilter>(None, None) {
                    self.active_proc_amp = filter.cast::<IAMVideoProcAmp>().ok();
                    self.active_cam_ctrl = filter.cast::<IAMCameraControl>().ok();
                    self.active_filter = Some(filter);
                }
            }
        }

        self.read_all_properties()
    }

    /// Lê faixas, padrões, flags e valores correntes de todas as propriedades `ProcAmp` e `CameraControl`.
    pub fn read_all_properties(&self) -> Vec<CameraProperty> {
        let mut props = Vec::new();

        // 1. Propriedades de Imagem, Luz e Cor (IAMVideoProcAmp)
        let standard_proc_ids = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13];
        for id in 0..MAX_PROBED_PROPERTY_ID {
            let is_known = standard_proc_ids.contains(&id);
            let (name_pt, name_tech, desc, fallback) = proc_amp_metadata(id);

            let mut supported = false;
            let mut min = fallback.0;
            let mut max = fallback.1;
            let mut step = fallback.2;
            let mut def = fallback.3;
            let mut caps = FLAG_MANUAL;
            let mut val = def;
            let mut flags = FLAG_MANUAL;

            if let Some(pa) = &self.active_proc_amp {
                // SAFETY: Ponteiros locais válidos passados para `GetRange` e `Get`.
                unsafe {
                    if pa
                        .GetRange(id, &mut min, &mut max, &mut step, &mut def, &mut caps)
                        .is_ok()
                    {
                        supported = true;
                        if step <= 0 {
                            step = 1;
                        }
                        if pa.Get(id, &mut val, &mut flags).is_err() {
                            val = def;
                            flags = if (caps & FLAG_AUTO) != 0 {
                                FLAG_AUTO
                            } else {
                                FLAG_MANUAL
                            };
                        }
                    }
                }
            }

            if supported || id <= 9 || id == 13 {
                props.push(CameraProperty {
                    category: ControlCategory::ProcAmp,
                    prop_id: id,
                    name_pt: if is_known {
                        name_pt.to_string()
                    } else {
                        format!("ProcAmp #{id}")
                    },
                    name_tech: if is_known {
                        name_tech.to_string()
                    } else {
                        format!("ExtendedProcAmp_{id}")
                    },
                    description: desc.to_string(),
                    supported,
                    min,
                    max,
                    step: step.max(1),
                    default_val: def,
                    value: val,
                    caps_flags: caps,
                    current_flags: flags,
                });
            }
        }

        // 2. Propriedades Ópticas, Exposição, Foco e PTZ (IAMCameraControl)
        // Ordenadas para exibir primeiro os controles mais usados (Zoom, Foco, Exposição, Íris, PTZ).
        let ordered_cam_ids: [i32; 24] = [
            3, 6, 4, 5, 0, 1, 2, 19, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 20, 21, 22, 23,
        ];
        let standard_cam_ids = [0, 1, 2, 3, 4, 5, 6, 19];

        for id in ordered_cam_ids {
            let is_known = standard_cam_ids.contains(&id);
            let (name_pt, name_tech, desc, fallback) = cam_ctrl_metadata(id);

            let mut supported = false;
            let mut min = fallback.0;
            let mut max = fallback.1;
            let mut step = fallback.2;
            let mut def = fallback.3;
            let mut caps = FLAG_MANUAL;
            let mut val = def;
            let mut flags = FLAG_MANUAL;

            if let Some(cc) = &self.active_cam_ctrl {
                // SAFETY: Ponteiros locais válidos passados para `GetRange` e `Get`.
                unsafe {
                    if cc
                        .GetRange(id, &mut min, &mut max, &mut step, &mut def, &mut caps)
                        .is_ok()
                    {
                        supported = true;
                        if min == 0 && max == 0 {
                            min = 0;
                            max = 1;
                            step = 1;
                        } else if step <= 0 {
                            step = 1;
                        }
                        if cc.Get(id, &mut val, &mut flags).is_err() {
                            val = def;
                            flags = if (caps & FLAG_AUTO) != 0 {
                                FLAG_AUTO
                            } else {
                                FLAG_MANUAL
                            };
                        }
                    }
                }
            }

            if supported || id <= 6 || id == 19 {
                props.push(CameraProperty {
                    category: ControlCategory::CameraControl,
                    prop_id: id,
                    name_pt: if is_known {
                        name_pt.to_string()
                    } else {
                        format!("Controle Óptico #{id}")
                    },
                    name_tech: if is_known {
                        name_tech.to_string()
                    } else {
                        format!("ExtendedCamCtrl_{id}")
                    },
                    description: desc.to_string(),
                    supported,
                    min,
                    max,
                    step: step.max(1),
                    default_val: def,
                    value: val,
                    caps_flags: caps,
                    current_flags: flags,
                });
            }
        }

        props
    }

    /// Aplica imediatamente o valor e as flags de uma propriedade no driver DirectShow
    /// e relê o estado confirmado pelo hardware.
    pub fn apply_property(&self, prop: &mut CameraProperty) -> std::result::Result<(), String> {
        if !prop.supported {
            return Ok(());
        }

        let flags = if prop.caps_flags == 0 {
            0
        } else if prop.is_auto() {
            FLAG_AUTO
        } else {
            FLAG_MANUAL
        };

        // SAFETY: Invoca `Set` e `Get` em interfaces COM válidas gerenciadas pela sessão.
        unsafe {
            match prop.category {
                ControlCategory::ProcAmp => {
                    if let Some(pa) = &self.active_proc_amp {
                        pa.Set(prop.prop_id, prop.value, flags)
                            .map_err(|e| format!("Erro ao aplicar {}: {e}", prop.name_pt))?;
                        let mut read_val = prop.value;
                        let mut read_flags = prop.current_flags;
                        if pa.Get(prop.prop_id, &mut read_val, &mut read_flags).is_ok() {
                            prop.value = read_val;
                            prop.current_flags = read_flags;
                        }
                    }
                }
                ControlCategory::CameraControl => {
                    if let Some(cc) = &self.active_cam_ctrl {
                        cc.Set(prop.prop_id, prop.value, flags)
                            .map_err(|e| format!("Erro ao aplicar {}: {e}", prop.name_pt))?;
                        let mut read_val = prop.value;
                        let mut read_flags = prop.current_flags;
                        if cc.Get(prop.prop_id, &mut read_val, &mut read_flags).is_ok() {
                            prop.value = read_val;
                            prop.current_flags = read_flags;
                        }
                    }
                }
            }
        }
        Ok(())
    }
    /// Chave estável usada para salvar/restaurar o perfil de uma câmera.
    ///
    /// No Windows a chave é o próprio nome amigável do DirectShow (comportamento original).
    pub fn profile_key(&self, index: usize) -> String {
        self.devices
            .get(index)
            .map(|d| d.friendly_name.clone())
            .unwrap_or_else(|| "DefaultCamera".to_string())
    }
}

impl Drop for DirectShowSession {
    fn drop(&mut self) {
        // Libera explicitamente todas as interfaces COM antes de encerrar o apartamento COM.
        self.active_proc_amp = None;
        self.active_cam_ctrl = None;
        self.active_filter = None;
        self.monikers.clear();

        if self.com_initialized {
            // SAFETY: Pareado estritamente com `CoInitializeEx` bem-sucedido em `new()`.
            unsafe {
                CoUninitialize();
            }
        }
    }
}
