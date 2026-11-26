//! Modelos de domínio e metadados das propriedades DirectShow suportadas pelo MyWebCam.

use serde::{Deserialize, Serialize};

/// Flag DirectShow que indica controle em modo automático (`VideoProcAmp_Flags_Auto` / `CameraControl_Flags_Auto`).
pub const FLAG_AUTO: i32 = 1;

/// Flag DirectShow que indica controle em modo manual (`VideoProcAmp_Flags_Manual` / `CameraControl_Flags_Manual`).
pub const FLAG_MANUAL: i32 = 2;

/// Categoria de interface DirectShow à qual uma propriedade pertence.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ControlCategory {
    /// Propriedades de imagem, luz e cor (`IAMVideoProcAmp`).
    ProcAmp,
    /// Propriedades ópticas, exposição, foco e enquadramento PTZ (`IAMCameraControl`).
    CameraControl,
}

/// Tipo de controle visual mais adequado para exibir e editar uma propriedade na interface.
/// Variantes exclusivas de uma plataforma ficam inertes na outra (ex.: `ExposureEv` é do
/// DirectShow e `Exposure100us` é do V4L2), por isso o `allow(dead_code)` condicional.
#[cfg_attr(target_os = "linux", allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlWidgetKind {
    /// Controle deslizante numérico padrão com botões de passo fino.
    Slider,
    /// Alternador binário (Desativado / Ativado).
    Toggle,
    /// Seletor de frequência da rede elétrica anti-flicker (Desativado / 50 Hz / 60 Hz).
    PowerLineFreq,
    /// Temperatura de cor exibida em Kelvin (ex.: `4500 K`).
    Kelvin,
    /// Exposição exibida em EV e fração de segundo (ex.: `-5 (1/32s)`).
    ExposureEv,
    /// Exposição do V4L2 em unidades de 100 µs (`exposure_time_absolute`), exibida em ms/µs.
    Exposure100us,
    /// Valor exibido como porcentagem (ex.: `100%`).
    Percentage,
}

/// Representa uma propriedade individual de hardware da webcam com seus limites e estado atual.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CameraProperty {
    pub category: ControlCategory,
    pub prop_id: i32,
    pub name_pt: String,
    pub name_tech: String,
    pub description: String,
    pub supported: bool,
    pub min: i32,
    pub max: i32,
    pub step: i32,
    pub default_val: i32,
    pub value: i32,
    pub caps_flags: i32,
    pub current_flags: i32,
}

impl CameraProperty {
    /// Retorna `true` se o hardware suporta modo automático para esta propriedade.
    pub fn supports_auto(&self) -> bool {
        (self.caps_flags & FLAG_AUTO) != 0
    }

    /// Retorna `true` se o hardware suporta modo manual para esta propriedade.
    pub fn supports_manual(&self) -> bool {
        (self.caps_flags & FLAG_MANUAL) != 0 || self.caps_flags == 0
    }

    /// Retorna `true` se a propriedade está atualmente configurada em modo automático.
    pub fn is_auto(&self) -> bool {
        (self.current_flags & FLAG_AUTO) != 0
    }

    /// Define se o estado padrão de fábrica esperado desta propriedade é automático.
    ///
    /// No DirectShow, Balanço de Branco (`ProcAmp #7`), Exposição (`CameraControl #4`)
    /// e Foco (`CameraControl #6`) costumam vir habilitados em modo automático por padrão.
    pub fn default_is_auto(&self) -> bool {
        self.supports_auto()
            && ((self.category == ControlCategory::ProcAmp && self.prop_id == 7)
                || (self.category == ControlCategory::CameraControl
                    && (self.prop_id == 4 || self.prop_id == 6)))
    }

    /// Indica se o valor ou modo atual diverge do padrão de fábrica da câmera.
    pub fn is_modified(&self) -> bool {
        if !self.supported {
            return false;
        }
        if self.supports_auto() && self.is_auto() != self.default_is_auto() {
            return true;
        }
        !self.is_auto() && self.value != self.default_val
    }

    /// Determina o tipo de widget ideal para renderizar esta propriedade na UI.
    pub fn widget_kind(&self) -> ControlWidgetKind {
        #[cfg(target_os = "linux")]
        {
            self.widget_kind_linux()
        }
        #[cfg(not(target_os = "linux"))]
        {
            self.widget_kind_windows()
        }
    }

    /// Mapeamento de widgets do backend Windows/DirectShow (comportamento original, inalterado).
    #[cfg(not(target_os = "linux"))]
    fn widget_kind_windows(&self) -> ControlWidgetKind {
        match (self.category, self.prop_id) {
            (ControlCategory::ProcAmp, 6) | (ControlCategory::ProcAmp, 8) => {
                if self.min == 0 && self.max == 1 {
                    ControlWidgetKind::Toggle
                } else {
                    ControlWidgetKind::Slider
                }
            }
            (ControlCategory::ProcAmp, 7) => ControlWidgetKind::Kelvin,
            (ControlCategory::ProcAmp, 13) => ControlWidgetKind::PowerLineFreq,
            (ControlCategory::CameraControl, 3) => ControlWidgetKind::Percentage,
            (ControlCategory::CameraControl, 4) => ControlWidgetKind::ExposureEv,
            (ControlCategory::CameraControl, 19) => ControlWidgetKind::Toggle,
            _ => {
                if (self.min == 0 && self.max == 1 && self.step == 1)
                    || (self.min == 0 && self.max == 0)
                {
                    ControlWidgetKind::Toggle
                } else {
                    ControlWidgetKind::Slider
                }
            }
        }
    }

    /// Mapeamento de widgets do backend Linux/V4L2.
    ///
    /// Diferenças obrigatórias em relação ao Windows: a exposição do V4L2 é expressa em
    /// unidades de 100 µs (não existe escala EV do DirectShow) e o zoom usa unidades
    /// arbitrárias do driver (não é porcentagem). Balanço de branco continua em Kelvin real.
    #[cfg(target_os = "linux")]
    fn widget_kind_linux(&self) -> ControlWidgetKind {
        match (self.category, self.prop_id) {
            (ControlCategory::ProcAmp, 6) | (ControlCategory::ProcAmp, 8) => {
                if self.min == 0 && self.max == 1 {
                    ControlWidgetKind::Toggle
                } else {
                    ControlWidgetKind::Slider
                }
            }
            (ControlCategory::ProcAmp, 7) => ControlWidgetKind::Kelvin,
            (ControlCategory::ProcAmp, 13) => ControlWidgetKind::PowerLineFreq,
            (ControlCategory::CameraControl, 3) => ControlWidgetKind::Slider,
            (ControlCategory::CameraControl, 4) => ControlWidgetKind::Exposure100us,
            (ControlCategory::CameraControl, 19) => ControlWidgetKind::Toggle,
            _ => {
                if (self.min == 0 && self.max == 1 && self.step == 1)
                    || (self.min == 0 && self.max == 0)
                {
                    ControlWidgetKind::Toggle
                } else {
                    ControlWidgetKind::Slider
                }
            }
        }
    }

    /// Formata o valor atual da propriedade para exibição legível no badge lateral.
    pub fn formatted_value(&self) -> String {
        if !self.supported {
            return "N/D".to_string();
        }
        match self.widget_kind() {
            ControlWidgetKind::Toggle => {
                if self.value != 0 {
                    "Ativado".to_string()
                } else {
                    "Desativado".to_string()
                }
            }
            ControlWidgetKind::PowerLineFreq => match self.value {
                0 => "Desativado".to_string(),
                1 => "50 Hz".to_string(),
                2 => "60 Hz".to_string(),
                v => format!("{v}"),
            },
            ControlWidgetKind::Kelvin => format!("{} K", self.value),
            ControlWidgetKind::Percentage => format!("{}%", self.value),
            ControlWidgetKind::ExposureEv => {
                if self.value < 0 {
                    let denom = 1_i64 << (-self.value).clamp(0, 20);
                    format!("{} (1/{}s)", self.value, denom)
                } else {
                    format!("+{} EV", self.value)
                }
            }
            ControlWidgetKind::Exposure100us => {
                // `exposure_time_absolute` do V4L2 é medido em unidades de 100 µs.
                let micros = i64::from(self.value) * 100;
                if micros >= 1000 {
                    format!("{},{:01} ms", micros / 1000, (micros % 1000) / 100)
                } else {
                    format!("{micros} µs")
                }
            }
            ControlWidgetKind::Slider => format!("{}", self.value),
        }
    }
}

/// Informações básicas de um dispositivo de captura de vídeo enumerado via DirectShow.
#[derive(Clone, Debug)]
pub struct CameraDeviceInfo {
    pub index: usize,
    pub friendly_name: String,
    pub has_proc_amp: bool,
    pub has_cam_ctrl: bool,
    pub supported_count: usize,
}

/// Retorna metadados amigáveis (nome em PT-BR, nome técnico, descrição e faixa padrão de fallback)
/// para os IDs da interface `IAMVideoProcAmp`.
pub fn proc_amp_metadata(
    prop_id: i32,
) -> (
    &'static str,
    &'static str,
    &'static str,
    (i32, i32, i32, i32),
) {
    match prop_id {
        0 => (
            "Brilho",
            "Brightness",
            "Nível de luminosidade geral da imagem",
            (0, 255, 1, 128),
        ),
        1 => (
            "Contraste",
            "Contrast",
            "Diferença entre tons claros e escuros",
            (0, 255, 1, 128),
        ),
        2 => (
            "Matiz",
            "Hue",
            "Deslocamento de tonalidade cromática",
            (-180, 180, 1, 0),
        ),
        3 => (
            "Saturação",
            "Saturation",
            "Intensidade e vivacidade das cores",
            (0, 255, 1, 128),
        ),
        4 => (
            "Nitidez",
            "Sharpness",
            "Realce de bordas e detalhes finos",
            (0, 255, 1, 128),
        ),
        5 => (
            "Gama",
            "Gamma",
            "Correção de curva de luminância média",
            (100, 500, 1, 220),
        ),
        6 => (
            "Modo Colorido",
            "Color Enable",
            "Alterna entre imagem colorida e monocromática",
            (0, 1, 1, 1),
        ),
        7 => (
            "Balanço de Branco",
            "White Balance",
            "Temperatura de cor em Kelvin (frio a quente)",
            (2000, 6500, 10, 4000),
        ),
        8 => (
            "Compensação Contraluz",
            "Backlight Comp",
            "Corrige exposição quando há luz forte atrás",
            (0, 1, 1, 0),
        ),
        9 => (
            "Ganho (ISO)",
            "Gain",
            "Amplificação eletrônica de sinal em baixa luz",
            (0, 255, 1, 0),
        ),
        10 => (
            "Multiplicador Digital",
            "Digital Multiplier",
            "Fator de ampliação digital do processador",
            (100, 400, 1, 100),
        ),
        11 => (
            "Limite Zoom Digital",
            "Digital Mult Limit",
            "Teto máximo para multiplicação digital",
            (100, 400, 1, 200),
        ),
        12 => (
            "Componente WB",
            "WhiteBalance Comp",
            "Ajuste fino de canais de balanço de branco",
            (0, 255, 1, 128),
        ),
        13 => (
            "Frequência Anti-Flicker",
            "PowerLine Frequency",
            "Evita cintilação da rede elétrica (50Hz / 60Hz)",
            (1, 2, 1, 2),
        ),
        _ => (
            "Opção de Imagem",
            "Extended ProcAmp",
            "Propriedade adicional do driver de vídeo",
            (0, 255, 1, 128),
        ),
    }
}

/// Retorna metadados amigáveis (nome em PT-BR, nome técnico, descrição e faixa padrão de fallback)
/// para os IDs da interface `IAMCameraControl`.
pub fn cam_ctrl_metadata(
    prop_id: i32,
) -> (
    &'static str,
    &'static str,
    &'static str,
    (i32, i32, i32, i32),
) {
    match prop_id {
        0 => (
            "Panorâmica (Pan)",
            "Pan",
            "Deslocamento horizontal do enquadramento (PTZ)",
            (-10, 10, 1, 0),
        ),
        1 => (
            "Inclinação (Tilt)",
            "Tilt",
            "Deslocamento vertical do enquadramento (PTZ)",
            (-10, 10, 1, 0),
        ),
        2 => (
            "Rotação (Roll)",
            "Roll",
            "Rotação angular no eixo da lente",
            (-180, 180, 1, 0),
        ),
        3 => (
            "Zoom",
            "Zoom",
            "Aproximação óptica/digital do quadro",
            (100, 500, 1, 100),
        ),
        4 => (
            "Exposição",
            "Exposure",
            "Tempo de exposição por quadro (valores EV)",
            (-11, -2, 1, -5),
        ),
        5 => (
            "Abertura (Íris)",
            "Iris",
            "Controle físico de abertura do diafragma",
            (0, 100, 1, 50),
        ),
        6 => (
            "Foco Óptico",
            "Focus",
            "Distância focal da lente (0 = Infinito, Máx = Macro)",
            (0, 250, 5, 0),
        ),
        19 => (
            "Compensação Pouca Luz",
            "Low Light Compensation",
            "Prioriza exposição clara reduzindo FPS se escuro",
            (0, 1, 1, 1),
        ),
        _ => (
            "Controle Óptico",
            "Extended CamCtrl",
            "Propriedade óptica específica do hardware",
            (0, 100, 1, 0),
        ),
    }
}
