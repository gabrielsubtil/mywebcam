//! Camada de acesso direto ao V4L2 (Video4Linux2) para enumeração e controle de webcams no Linux.
//!
//! Substitui, no Linux, a camada COM/DirectShow do Windows mantendo exatamente a mesma
//! superfície usada pela interface (`new`/`refresh_devices`/`bind_device`/`read_all_properties`/
//! `apply_property`). O acesso é feito por ioctls `VIDIOC_*` diretos via `libc`, portanto o
//! binário **não** depende de `v4l2-ctl`, `v4l-utils` ou qualquer biblioteca extra em runtime.
//!
//! Regras de honestidade adotadas nesta camada:
//! * nunca abrimos stream (`VIDIOC_REQBUFS` / `VIDIOC_STREAMON`): apenas o plano de controle;
//! * controles ausentes no hardware ficam com `supported = false` (a UI mostra "N/D");
//! * todo `set` é seguido de `get` e o valor devolvido é o que o hardware confirmou;
//! * nós de metadados (`V4L2_CAP_META_CAPTURE`) e nós sem captura não são enumerados;
//! * modos automáticos são aplicados **antes** dos valores manuais do mesmo controle.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::CString;
use std::io;
use std::os::unix::io::RawFd;
use std::path::Path;

use crate::models::{
    CameraDeviceInfo, CameraProperty, ControlCategory, FLAG_AUTO, FLAG_MANUAL, cam_ctrl_metadata,
    proc_amp_metadata,
};

// A codificação de `_IOC` usada abaixo (asm-generic: x86, x86_64, aarch64, arm, riscv) é
// verificada nos testes contra `/usr/include/linux/videodev2.h`. Arquiteturas com codificação
// própria (powerpc, mips, sparc) compilariam com request codes errados e falhariam em runtime,
// por isso a falha acontece em tempo de compilação — o produto é x86_64 e aarch64 é o único
// alvo alternativo validado (mesma ABI de `_IOC`). Windows não é afetado: este módulo só existe
// no build Linux.
#[cfg(all(
    target_os = "linux",
    not(any(target_arch = "x86_64", target_arch = "aarch64"))
))]
compile_error!(
    "MyWebCam: a camada V4L2 usa a codificação _IOC de asm-generic e só foi verificada em \
     x86_64 (produto) e aarch64. Compile para uma dessas arquiteturas ou implemente os request \
     codes específicos desta arquitetura em src/v4l2.rs."
);

// ---------------------------------------------------------------------------
// ioctl: construção dos request codes (_IOC) para x86_64/aarch64 Linux
// ---------------------------------------------------------------------------

const IOC_NRSHIFT: u32 = 0;
const IOC_TYPESHIFT: u32 = 8;
const IOC_SIZESHIFT: u32 = 16;
const IOC_DIRSHIFT: u32 = 30;
const IOC_READ: u32 = 2;
const IOC_WRITE: u32 = 1;
/// Letra de tipo usada por todos os ioctls do V4L2.
const VIDIOC_TYPE: u8 = b'V';

const fn ioc(dir: u32, ty: u8, nr: u8, size: usize) -> u64 {
    ((dir as u64) << IOC_DIRSHIFT)
        | ((ty as u64) << IOC_TYPESHIFT)
        | ((nr as u64) << IOC_NRSHIFT)
        | ((size as u64) << IOC_SIZESHIFT)
}

const fn ior<T>(nr: u8) -> u64 {
    ioc(IOC_READ, VIDIOC_TYPE, nr, size_of::<T>())
}

const fn iowr<T>(nr: u8) -> u64 {
    ioc(IOC_READ | IOC_WRITE, VIDIOC_TYPE, nr, size_of::<T>())
}

/// `struct v4l2_capability` (104 bytes).
#[repr(C)]
#[derive(Clone, Copy)]
struct V4l2Capability {
    driver: [u8; 16],
    card: [u8; 32],
    bus_info: [u8; 32],
    version: u32,
    capabilities: u32,
    device_caps: u32,
    reserved: [u32; 3],
}

/// `struct v4l2_queryctrl` (68 bytes).
#[repr(C)]
struct V4l2QueryCtrl {
    id: u32,
    type_: u32,
    name: [u8; 32],
    minimum: i32,
    maximum: i32,
    step: i32,
    default_value: i32,
    flags: u32,
    reserved: [u32; 2],
}

/// `struct v4l2_control` (8 bytes).
#[repr(C)]
struct V4l2Control {
    id: u32,
    value: i32,
}

/// `struct v4l2_querymenu` (44 bytes).
#[repr(C)]
struct V4l2QueryMenu {
    id: u32,
    index: u32,
    name: [u8; 32],
    reserved: u32,
}

const VIDIOC_QUERYCAP: u64 = ior::<V4l2Capability>(0);
const VIDIOC_QUERYCTRL: u64 = iowr::<V4l2QueryCtrl>(36);
const VIDIOC_QUERYMENU: u64 = iowr::<V4l2QueryMenu>(37);
const VIDIOC_G_CTRL: u64 = iowr::<V4l2Control>(27);
const VIDIOC_S_CTRL: u64 = iowr::<V4l2Control>(28);

// Bits de capacidade relevantes.
const V4L2_CAP_VIDEO_CAPTURE: u32 = 0x0000_0001;
const V4L2_CAP_VIDEO_CAPTURE_MPLANE: u32 = 0x0000_1000;
const V4L2_CAP_META_CAPTURE: u32 = 0x0080_0000;
const V4L2_CAP_DEVICE_CAPS: u32 = 0x8000_0000;

// Flags de controle.
const V4L2_CTRL_FLAG_NEXT_CTRL: u32 = 0x8000_0000;
pub const V4L2_CTRL_FLAG_DISABLED: u32 = 0x0000_0001;
pub const V4L2_CTRL_FLAG_READ_ONLY: u32 = 0x0000_0004;
pub const V4L2_CTRL_FLAG_INACTIVE: u32 = 0x0000_0010;

// Tipos de controle.
const CTRL_TYPE_INTEGER: u32 = 1;
const CTRL_TYPE_BOOLEAN: u32 = 2;
const CTRL_TYPE_MENU: u32 = 3;
const CTRL_TYPE_BUTTON: u32 = 4;
const CTRL_TYPE_INTEGER_MENU: u32 = 9;
const CTRL_TYPE_CTRL_CLASS: u32 = 6;
const CTRL_TYPE_BITMASK: u32 = 8;

/// Classes de controle (bits altos do CID).
const V4L2_CTRL_CLASS_USER: u32 = 0x0098_0000;
const V4L2_CTRL_CLASS_CAMERA: u32 = 0x009a_0000;

// ---------------------------------------------------------------------------
// IDs lógicos usados pela interface (idênticos aos do backend Windows)
// ---------------------------------------------------------------------------

/// `V4L2_CID_BASE` + n — bloco "User Controls" (imagem/cor).
mod user_cid {
    pub const BRIGHTNESS: u32 = 0x0098_0900;
    pub const CONTRAST: u32 = 0x0098_0901;
    pub const SATURATION: u32 = 0x0098_0902;
    pub const HUE: u32 = 0x0098_0903;
    pub const AUTO_WHITE_BALANCE: u32 = 0x0098_090c;
    pub const GAMMA: u32 = 0x0098_0910;
    pub const GAIN: u32 = 0x0098_0913;
    pub const POWER_LINE_FREQUENCY: u32 = 0x0098_0918;
    pub const WHITE_BALANCE_TEMPERATURE: u32 = 0x0098_091a;
    pub const SHARPNESS: u32 = 0x0098_091b;
    pub const BACKLIGHT_COMPENSATION: u32 = 0x0098_091c;
}

/// `V4L2_CID_CAMERA_CLASS_BASE` + n — bloco "Camera Controls" (óptica/exposição).
mod camera_cid {
    pub const EXPOSURE_AUTO: u32 = 0x009a_0901;
    pub const EXPOSURE_ABSOLUTE: u32 = 0x009a_0902;
    pub const PAN_ABSOLUTE: u32 = 0x009a_0908;
    pub const TILT_ABSOLUTE: u32 = 0x009a_0909;
    pub const FOCUS_ABSOLUTE: u32 = 0x009a_090a;
    pub const FOCUS_AUTO: u32 = 0x009a_090c;
    pub const ZOOM_ABSOLUTE: u32 = 0x009a_090d;
}

/// Valor do item de menu que representa o modo manual padrão do V4L2 (`V4L2_EXPOSURE_MANUAL`).
const V4L2_MODE_MANUAL: i32 = 1;

/// Associação entre um ID lógico do MyWebCam e os CIDs V4L2 que o realizam.
struct CidMap {
    category: ControlCategory,
    prop_id: i32,
    value_cid: u32,
    /// Controle que alterna automático/manual (booleano ou menu), quando existe.
    auto_cid: Option<u32>,
}

/// Tabela de tradução ID lógico (UI, igual ao Windows) → CIDs V4L2 reais.
const CID_MAPS: &[CidMap] = &[
    // Imagem, luz e cor (IAMVideoProcAmp equivalente)
    CidMap {
        category: ControlCategory::ProcAmp,
        prop_id: 0,
        value_cid: user_cid::BRIGHTNESS,
        auto_cid: None,
    },
    CidMap {
        category: ControlCategory::ProcAmp,
        prop_id: 1,
        value_cid: user_cid::CONTRAST,
        auto_cid: None,
    },
    CidMap {
        category: ControlCategory::ProcAmp,
        prop_id: 2,
        value_cid: user_cid::HUE,
        auto_cid: None,
    },
    CidMap {
        category: ControlCategory::ProcAmp,
        prop_id: 3,
        value_cid: user_cid::SATURATION,
        auto_cid: None,
    },
    CidMap {
        category: ControlCategory::ProcAmp,
        prop_id: 4,
        value_cid: user_cid::SHARPNESS,
        auto_cid: None,
    },
    CidMap {
        category: ControlCategory::ProcAmp,
        prop_id: 5,
        value_cid: user_cid::GAMMA,
        auto_cid: None,
    },
    CidMap {
        category: ControlCategory::ProcAmp,
        prop_id: 7,
        value_cid: user_cid::WHITE_BALANCE_TEMPERATURE,
        auto_cid: Some(user_cid::AUTO_WHITE_BALANCE),
    },
    CidMap {
        category: ControlCategory::ProcAmp,
        prop_id: 8,
        value_cid: user_cid::BACKLIGHT_COMPENSATION,
        auto_cid: None,
    },
    CidMap {
        category: ControlCategory::ProcAmp,
        prop_id: 9,
        value_cid: user_cid::GAIN,
        auto_cid: None,
    },
    CidMap {
        category: ControlCategory::ProcAmp,
        prop_id: 13,
        value_cid: user_cid::POWER_LINE_FREQUENCY,
        auto_cid: None,
    },
    // Óptica, exposição e foco (IAMCameraControl equivalente)
    CidMap {
        category: ControlCategory::CameraControl,
        prop_id: 0,
        value_cid: camera_cid::PAN_ABSOLUTE,
        auto_cid: None,
    },
    CidMap {
        category: ControlCategory::CameraControl,
        prop_id: 1,
        value_cid: camera_cid::TILT_ABSOLUTE,
        auto_cid: None,
    },
    CidMap {
        category: ControlCategory::CameraControl,
        prop_id: 3,
        value_cid: camera_cid::ZOOM_ABSOLUTE,
        auto_cid: None,
    },
    CidMap {
        category: ControlCategory::CameraControl,
        prop_id: 4,
        value_cid: camera_cid::EXPOSURE_ABSOLUTE,
        auto_cid: Some(camera_cid::EXPOSURE_AUTO),
    },
    CidMap {
        category: ControlCategory::CameraControl,
        prop_id: 6,
        value_cid: camera_cid::FOCUS_ABSOLUTE,
        auto_cid: Some(camera_cid::FOCUS_AUTO),
    },
];

/// IDs lógicos de câmera na ordem em que a interface os exibe.
const ORDERED_CAM_IDS: [i32; 24] = [
    3, 6, 4, 5, 0, 1, 2, 19, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 20, 21, 22, 23,
];
const STANDARD_CAM_IDS: [i32; 8] = [0, 1, 2, 3, 4, 5, 6, 19];
const STANDARD_PROC_IDS: [i32; 14] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13];

/// Localiza o mapa de CIDs de um ID lógico, se existir.
fn cid_map(category: ControlCategory, prop_id: i32) -> Option<&'static CidMap> {
    CID_MAPS
        .iter()
        .find(|m| m.category == category && m.prop_id == prop_id)
}

/// Informações completas de um controle V4L2 consultado no hardware.
#[derive(Clone, Debug)]
struct CtrlInfo {
    id: u32,
    name: String,
    type_: u32,
    min: i32,
    max: i32,
    step: i32,
    default_value: i32,
    flags: u32,
    menu: Vec<(i32, String)>,
}

impl CtrlInfo {
    fn is_disabled(&self) -> bool {
        self.flags & V4L2_CTRL_FLAG_DISABLED != 0 || self.type_ == CTRL_TYPE_CTRL_CLASS
    }

    /// Devolve `(valor_manual, valor_automático)` para um controle de modo.
    ///
    /// Em booleanos a convenção do V4L2 é `0 = manual`, `1 = automático`. Em menus
    /// (ex.: `auto_exposure`) o item `1` é `V4L2_EXPOSURE_MANUAL`; o modo automático é
    /// o item padrão do driver (aqui "Aperture Priority Mode" = 3) quando ele não for o
    /// manual, senão o primeiro item diferente do manual.
    fn mode_values(&self) -> Option<(i32, i32)> {
        if self.type_ == CTRL_TYPE_BOOLEAN {
            return Some((0, 1));
        }
        if self.menu.is_empty() {
            return None;
        }
        let manual = self
            .menu
            .iter()
            .map(|(v, _)| *v)
            .find(|v| *v == V4L2_MODE_MANUAL)
            .unwrap_or_else(|| self.menu.iter().map(|(v, _)| *v).min().unwrap_or(0));
        let auto = if self.default_value != manual
            && self.menu.iter().any(|(v, _)| *v == self.default_value)
        {
            self.default_value
        } else {
            self.menu.iter().map(|(v, _)| *v).find(|v| *v != manual)?
        };
        Some((manual, auto))
    }

    /// Alinha um valor arbitrário ao passo real do controle.
    fn align(&self, value: i32) -> i32 {
        let step = if self.step > 0 { self.step } else { 1 };
        let clamped = value.clamp(self.min, self.max);
        let offset = (clamped - self.min) / step * step;
        (self.min + offset).clamp(self.min, self.max)
    }

    /// Nome legível do tipo de controle (usado no `--diagnose`).
    fn type_name(&self) -> &'static str {
        match self.type_ {
            CTRL_TYPE_INTEGER => "int",
            CTRL_TYPE_BOOLEAN => "bool",
            CTRL_TYPE_MENU => "menu",
            CTRL_TYPE_BUTTON => "button",
            CTRL_TYPE_INTEGER_MENU => "intmenu",
            CTRL_TYPE_CTRL_CLASS => "class",
            CTRL_TYPE_BITMASK => "bitmask",
            _ => "outro",
        }
    }
}

// ---------------------------------------------------------------------------
// Wrappers de syscall
// ---------------------------------------------------------------------------

fn xioctl<T>(fd: RawFd, request: u64, arg: &mut T) -> io::Result<()> {
    // SAFETY: `arg` aponta para uma struct #[repr(C)] válida e viva durante a chamada;
    // os request codes foram calculados com o mesmo `size_of::<T>()` usado aqui.
    let rc = unsafe { libc::ioctl(fd, request as libc::c_ulong, arg as *mut T) };
    if rc < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

fn cstr_from_buf(buf: &[u8]) -> String {
    let end = buf.iter().position(|b| *b == 0).unwrap_or(buf.len());
    String::from_utf8_lossy(&buf[..end]).trim().to_string()
}

/// Descritor aberto de um nó de captura V4L2.
struct V4lDevice {
    fd: RawFd,
    path: String,
}

impl V4lDevice {
    fn open(path: &str) -> Result<Self, String> {
        let c_path = CString::new(path).map_err(|_| format!("Caminho inválido: {path}"))?;
        // SAFETY: `c_path` é uma string C válida e terminada em NUL.
        let fd = unsafe { libc::open(c_path.as_ptr(), libc::O_RDWR | libc::O_CLOEXEC) };
        if fd < 0 {
            let err = io::Error::last_os_error();
            let hint = match err.raw_os_error() {
                Some(code) if code == libc::EACCES || code == libc::EPERM => {
                    " — sem permissão: adicione o usuário ao grupo `video`"
                }
                Some(code) if code == libc::ENOENT => {
                    " — dispositivo não existe mais (desconectado?)"
                }
                Some(code) if code == libc::EBUSY => " — dispositivo ocupado por outro aplicativo",
                _ => "",
            };
            return Err(format!("{path}: {err}{hint}"));
        }
        Ok(Self {
            fd,
            path: path.to_string(),
        })
    }

    fn query_cap(&self) -> Result<V4l2Capability, String> {
        let mut cap: V4l2Capability = unsafe { std::mem::zeroed() };
        xioctl(self.fd, VIDIOC_QUERYCAP, &mut cap)
            .map_err(|e| format!("VIDIOC_QUERYCAP falhou em {}: {e}", self.path))?;
        Ok(cap)
    }

    fn g_ctrl(&self, id: u32) -> Result<i32, String> {
        let mut ctrl = V4l2Control { id, value: 0 };
        xioctl(self.fd, VIDIOC_G_CTRL, &mut ctrl).map_err(|e| {
            format!(
                "VIDIOC_G_CTRL(0x{id:08x}) falhou: {e}{}",
                match e.raw_os_error() {
                    Some(code) if code == libc::EINVAL => " — controle não suportado",
                    Some(code) if code == libc::ERANGE => " — controle desativado no momento",
                    _ => "",
                }
            )
        })?;
        Ok(ctrl.value)
    }

    fn s_ctrl(&self, id: u32, value: i32) -> Result<(), String> {
        let mut ctrl = V4l2Control { id, value };
        xioctl(self.fd, VIDIOC_S_CTRL, &mut ctrl).map_err(|e| {
            format!(
                "VIDIOC_S_CTRL(0x{id:08x} = {value}) falhou: {e}{}",
                match e.raw_os_error() {
                    Some(code) if code == libc::EINVAL => " — valor fora da faixa ou não suportado",
                    Some(code) if code == libc::EBUSY =>
                        " — controle ocupado (modo automático ativo?)",
                    Some(code) if code == libc::EACCES => " — controle somente leitura",
                    _ => "",
                }
            )
        })
    }

    /// Consulta um controle; `None` quando o driver responde EINVAL (não existe).
    fn query_ctrl(&self, id: u32) -> Option<CtrlInfo> {
        let mut qc: V4l2QueryCtrl = unsafe { std::mem::zeroed() };
        qc.id = id;
        if xioctl(self.fd, VIDIOC_QUERYCTRL, &mut qc).is_err() {
            return None;
        }
        let mut menu = Vec::new();
        if qc.type_ == CTRL_TYPE_MENU || qc.type_ == CTRL_TYPE_INTEGER_MENU {
            for index in qc.minimum..=qc.maximum {
                let mut qm: V4l2QueryMenu = unsafe { std::mem::zeroed() };
                qm.id = qc.id & !V4L2_CTRL_FLAG_NEXT_CTRL;
                qm.index = index as u32;
                if xioctl(self.fd, VIDIOC_QUERYMENU, &mut qm).is_err() {
                    continue;
                }
                let label = if qc.type_ == CTRL_TYPE_INTEGER_MENU {
                    format!("{index}")
                } else {
                    cstr_from_buf(&qm.name)
                };
                menu.push((index, label));
            }
        }
        Some(CtrlInfo {
            id: qc.id & !V4L2_CTRL_FLAG_NEXT_CTRL,
            name: cstr_from_buf(&qc.name),
            type_: qc.type_,
            min: qc.minimum,
            max: qc.maximum,
            step: qc.step,
            default_value: qc.default_value,
            flags: qc.flags,
            menu,
        })
    }

    /// Enumera todos os controles expostos pelo driver (iteração `NEXT_CTRL`).
    fn query_all_ctrls(&self) -> HashMap<u32, CtrlInfo> {
        let mut out = HashMap::new();
        let mut next_id = V4L2_CTRL_FLAG_NEXT_CTRL;
        for _ in 0..512 {
            let Some(info) = self.query_ctrl(next_id) else {
                break;
            };
            if info.id == 0 {
                break;
            }
            let real_id = info.id;
            out.insert(real_id, info);
            next_id = real_id | V4L2_CTRL_FLAG_NEXT_CTRL;
        }
        out
    }
}

impl Drop for V4lDevice {
    fn drop(&mut self) {
        // SAFETY: `fd` foi aberto por `V4lDevice::open` e é fechado uma única vez aqui.
        unsafe {
            libc::close(self.fd);
        }
    }
}

// ---------------------------------------------------------------------------
// Aplicação de controles (testável: io injetável)
// ---------------------------------------------------------------------------

/// Operações de controle usadas para aplicar valores; permite testar as decisões
/// (ler → escrever → confirmar) sem hardware real.
trait CtrlIo {
    fn read_ctrl(&self, id: u32) -> Result<i32, String>;
    fn write_ctrl(&self, id: u32, value: i32) -> Result<(), String>;
}

impl CtrlIo for V4lDevice {
    fn read_ctrl(&self, id: u32) -> Result<i32, String> {
        self.g_ctrl(id)
    }

    fn write_ctrl(&self, id: u32, value: i32) -> Result<(), String> {
        self.s_ctrl(id, value)
    }
}

/// Aplica o modo automático/manual de um controle.
///
/// A leitura do modo atual é obrigatória: se o driver não responder, devolvemos erro em vez
/// de supor que o hardware já está no alvo. Depois da escrita o modo é relido e comparado.
fn apply_mode(
    io: &impl CtrlIo,
    info: &CtrlInfo,
    want_auto: bool,
    label: &str,
) -> Result<(), String> {
    let Some((manual_val, auto_val)) = info.mode_values() else {
        return Ok(());
    };
    let target = if want_auto { auto_val } else { manual_val };
    let current = io
        .read_ctrl(info.id)
        .map_err(|e| format!("{label}: falha ao ler o modo atual: {e}"))?;
    if current == target {
        return Ok(());
    }
    io.write_ctrl(info.id, target)
        .map_err(|e| format!("{label}: falha ao mudar modo: {e}"))?;
    let confirmed = io
        .read_ctrl(info.id)
        .map_err(|e| format!("{label}: falha ao confirmar o modo: {e}"))?;
    if confirmed != target {
        return Err(format!(
            "{label}: modo não confirmado (hardware respondeu {confirmed}, esperado {target})"
        ));
    }
    Ok(())
}

/// Aplica o valor numérico de um controle e devolve o valor confirmado pelo hardware.
///
/// Em controles somente leitura, a leitura atual é obrigatória: se falhar, devolvemos erro
/// em vez de aceitar o valor da interface como se o hardware o tivesse confirmado.
fn apply_value(io: &impl CtrlIo, info: &CtrlInfo, value: i32, label: &str) -> Result<i32, String> {
    if info.is_disabled() || info.flags & V4L2_CTRL_FLAG_READ_ONLY != 0 {
        let current = io
            .read_ctrl(info.id)
            .map_err(|e| format!("{label}: falha ao ler controle somente leitura: {e}"))?;
        if value != current {
            return Err(format!("{label} é somente leitura neste driver"));
        }
        return Ok(current);
    }
    let target = info.align(value);
    io.write_ctrl(info.id, target)
        .map_err(|e| format!("{label}: {e}"))?;
    let readback = io
        .read_ctrl(info.id)
        .map_err(|e| format!("{label}: falha ao reler após aplicar: {e}"))?;
    if readback != target {
        return Err(format!(
            "{label}: hardware respondeu {readback} em vez de {target}"
        ));
    }
    Ok(readback)
}

// ---------------------------------------------------------------------------
// Enumeração de nós de captura
// ---------------------------------------------------------------------------

/// Nó candidato descoberto no sistema de arquivos.
#[derive(Clone)]
struct CandidateNode {
    /// Caminho preferido para reabrir o dispositivo (`/dev/v4l/by-id/...` quando existe).
    path: String,
    /// Identificador estável derivado de `/dev/v4l/by-id` (sem o sufixo `-video-indexN`).
    stable_id: Option<String>,
}

/// Deriva um identificador estável a partir do nome de um symlink de `/dev/v4l/by-id`.
fn stable_id_from_by_id(name: &str) -> Option<String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return None;
    }
    // Remove sufixos do tipo "-video-index0" / "-video-index1".
    let base = match trimmed.rsplit_once("-video-index") {
        Some((head, tail)) if tail.chars().all(|c| c.is_ascii_digit()) => head,
        _ => trimmed,
    };
    Some(base.to_string())
}

fn is_video_node_name(name: &str) -> bool {
    name.strip_prefix("video")
        .map(|rest| !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()))
        .unwrap_or(false)
}

/// Duas câmeras homônimas recebem sufixos distintos derivados do `bus_info`.
fn dedupe_stable_ids(ids: &mut [String]) {
    let mut seen: Vec<String> = Vec::new();
    for id in ids.iter_mut() {
        let mut candidate = id.clone();
        let mut suffix = 2;
        while seen.contains(&candidate) {
            candidate = format!("{id}#{suffix}");
            suffix += 1;
        }
        seen.push(candidate.clone());
        *id = candidate;
    }
}

/// Monta uma chave de perfil única e determinística a partir da identidade do dispositivo.
///
/// Ordem de desambiguação:
/// 1. `linux:<stable>` (by-id, ou `path-videoN` quando não há by-id);
/// 2. `linux:<stable>@<bus_info>` no primeiro conflito de identidade (caso comum: dois nós de
///    captura da mesma webcam colapsam no mesmo base de by-id e compartilham o mesmo barramento);
/// 3. `...@<bus_info>#N`, sufixo crescente, quando a identidade ainda se repete (3+ nós do mesmo
///    dispositivo). Determinístico pela ordem de enumeração: nunca gera chave duplicada.
fn unique_profile_key(stable: &str, bus_info: &str, existing: &[String]) -> String {
    let base = format!("linux:{stable}");
    if !existing.iter().any(|k| k == &base) {
        return base;
    }
    let with_bus = format!("linux:{stable}@{}", bus_info.replace(' ', "_"));
    if !existing.iter().any(|k| k == &with_bus) {
        return with_bus;
    }
    let mut suffix = 2;
    loop {
        let candidate = format!("{with_bus}#{suffix}");
        if !existing.iter().any(|k| k == &candidate) {
            return candidate;
        }
        suffix += 1;
    }
}

// ---------------------------------------------------------------------------
// Sessão V4L2 (mesma API pública da sessão DirectShow)
// ---------------------------------------------------------------------------

/// Gerencia a enumeração V4L2 e o dispositivo de captura vinculado no momento.
pub struct V4l2Session {
    /// Câmeras de captura detectadas (nunca nós de metadados).
    pub devices: Vec<CameraDeviceInfo>,
    /// Chave estável de perfil por câmera, paralela a `devices`.
    profile_keys: Vec<String>,
    /// Caminho usado para reabrir cada câmera, paralelo a `devices`.
    device_paths: Vec<String>,
    active: Option<V4lDevice>,
    controls: RefCell<HashMap<u32, CtrlInfo>>,
    /// Último erro de abertura/IO, para a interface exibir a causa real.
    pub open_error: Option<String>,
}

impl V4l2Session {
    /// Enumerá os dispositivos de captura de vídeo disponíveis no sistema.
    pub fn new() -> Self {
        let mut session = Self {
            devices: Vec::new(),
            profile_keys: Vec::new(),
            device_paths: Vec::new(),
            active: None,
            controls: RefCell::new(HashMap::new()),
            open_error: None,
        };
        session.refresh_devices();
        session
    }

    /// Re-enumera as câmeras de captura (ignorando nós de metadados).
    pub fn refresh_devices(&mut self) {
        self.devices.clear();
        self.profile_keys.clear();
        self.device_paths.clear();
        self.active = None;
        self.open_error = None;
        self.controls.borrow_mut().clear();

        for node in discover_capture_nodes() {
            let Ok(dev) = V4lDevice::open(&node.path) else {
                continue;
            };
            let Ok(cap) = dev.query_cap() else { continue };
            let caps = if cap.capabilities & V4L2_CAP_DEVICE_CAPS != 0 {
                cap.device_caps
            } else {
                cap.capabilities
            };
            let is_capture = caps & (V4L2_CAP_VIDEO_CAPTURE | V4L2_CAP_VIDEO_CAPTURE_MPLANE) != 0;
            if !is_capture || caps & V4L2_CAP_META_CAPTURE != 0 {
                continue;
            }
            let card = cstr_from_buf(&cap.card);
            let bus_info = cstr_from_buf(&cap.bus_info);
            let ctrls = dev.query_all_ctrls();
            let supported = count_supported(&ctrls);
            self.devices.push(CameraDeviceInfo {
                index: self.devices.len(),
                friendly_name: if card.is_empty() {
                    format!("Câmera #{}", self.devices.len() + 1)
                } else {
                    card
                },
                has_proc_amp: ctrls
                    .keys()
                    .any(|id| *id & 0xFFFF_0000 == V4L2_CTRL_CLASS_USER),
                has_cam_ctrl: ctrls
                    .keys()
                    .any(|id| *id & 0xFFFF_0000 == V4L2_CTRL_CLASS_CAMERA),
                supported_count: supported,
            });
            let stable = node.stable_id.unwrap_or_else(|| {
                format!("path-{}", node.path.rsplit('/').next().unwrap_or("video"))
            });
            // Desambigua por identidade (by-id + barramento) e, se ainda colidir, por índice.
            let key = unique_profile_key(&stable, &bus_info, &self.profile_keys);
            self.profile_keys.push(key);
            self.device_paths.push(node.path);
        }

        // Nomes amigáveis homônimos recebem um sufixo visível para não confundir a UI.
        let mut names: Vec<String> = self
            .devices
            .iter()
            .map(|d| d.friendly_name.clone())
            .collect();
        dedupe_stable_ids(&mut names);
        for (dev, name) in self.devices.iter_mut().zip(names) {
            dev.friendly_name = name;
        }
    }

    /// Chave estável usada para salvar/restaurar o perfil de uma câmera.
    pub fn profile_key(&self, index: usize) -> String {
        self.profile_keys
            .get(index)
            .cloned()
            .unwrap_or_else(|| "linux:DefaultCamera".to_string())
    }

    /// Mensagem clara para a interface quando nenhuma câmera de captura foi encontrada.
    pub fn no_device_message(&self) -> String {
        "Nenhuma câmera de captura V4L2 encontrada (/dev/video*). Verifique a conexão e o grupo `video`."
            .to_string()
    }

    /// Vincula o dispositivo pelo índice e lê suas propriedades atuais.
    ///
    /// Nunca inicia stream de vídeo: apenas o plano de controle é usado.
    pub fn bind_device(&mut self, index: usize) -> Vec<CameraProperty> {
        self.active = None;
        self.controls.borrow_mut().clear();
        self.open_error = None;

        if let Some(path) = self.device_paths.get(index).cloned() {
            match V4lDevice::open(&path) {
                Ok(dev) => {
                    let ctrls = dev.query_all_ctrls();
                    *self.controls.borrow_mut() = ctrls;
                    self.active = Some(dev);
                }
                Err(err) => self.open_error = Some(err),
            }
        }
        self.read_all_properties()
    }

    /// Lê faixas, padrões, flags e valores correntes de todos os controles mapeados.
    pub fn read_all_properties(&self) -> Vec<CameraProperty> {
        let mut props = Vec::new();
        let ctrls = self.controls.borrow();
        let dev = self.active.as_ref();

        // Lê o estado real (valor e modo) direto do hardware vinculado.
        let read_state = |value_cid: u32, auto_cid: Option<u32>| -> (Option<i32>, Option<bool>) {
            let value = dev.and_then(|d| d.g_ctrl(value_cid).ok());
            let auto = match (dev, auto_cid) {
                (Some(d), Some(cid)) => match (
                    d.g_ctrl(cid).ok(),
                    ctrls.get(&cid).and_then(|a| a.mode_values()),
                ) {
                    (Some(current), Some((manual_val, _))) => Some(current != manual_val),
                    _ => None,
                },
                _ => None,
            };
            (value, auto)
        };

        for id in 0..24_i32 {
            let is_known = STANDARD_PROC_IDS.contains(&id);
            let (name_pt, name_tech, desc, fallback) = proc_amp_metadata(id);
            let mapped = cid_map(ControlCategory::ProcAmp, id)
                .and_then(|m| ctrls.get(&m.value_cid).map(|c| (m, c)));
            if mapped.is_none() && !(id <= 9 || id == 13) {
                continue;
            }
            let state = mapped.map(|(m, _)| read_state(m.value_cid, m.auto_cid));
            props.push(build_property(
                ControlCategory::ProcAmp,
                id,
                is_known,
                name_pt,
                name_tech,
                desc,
                fallback,
                mapped,
                &ctrls,
                state,
            ));
        }

        for id in ORDERED_CAM_IDS {
            let is_known = STANDARD_CAM_IDS.contains(&id);
            let (name_pt, name_tech, desc, fallback) = cam_ctrl_metadata(id);
            let mapped = cid_map(ControlCategory::CameraControl, id)
                .and_then(|m| ctrls.get(&m.value_cid).map(|c| (m, c)));
            if mapped.is_none() && !(id <= 6 || id == 19) {
                continue;
            }
            let state = mapped.map(|(m, _)| read_state(m.value_cid, m.auto_cid));
            props.push(build_property(
                ControlCategory::CameraControl,
                id,
                is_known,
                name_pt,
                name_tech,
                desc,
                fallback,
                mapped,
                &ctrls,
                state,
            ));
        }

        props
    }

    /// Aplica valor/modo de uma propriedade no hardware e relê o estado confirmado.
    ///
    /// A ordem é sempre: primeiro o modo (automático ou manual), depois o valor manual.
    pub fn apply_property(&self, prop: &mut CameraProperty) -> std::result::Result<(), String> {
        if !prop.supported {
            return Err(format!(
                "{} não é suportado por esta câmera (nada foi alterado)",
                prop.name_pt
            ));
        }
        let Some(dev) = self.active.as_ref() else {
            return Err("Nenhuma câmera vinculada: reabra o dispositivo".to_string());
        };
        let Some(map) = cid_map(prop.category, prop.prop_id) else {
            return Err(format!("{} não tem equivalente V4L2", prop.name_pt));
        };
        let ctrls = self.controls.borrow();
        let Some(value_info) = ctrls.get(&map.value_cid) else {
            return Err(format!(
                "Controle V4L2 de {} não está mais presente",
                prop.name_pt
            ));
        };
        let auto_info = map.auto_cid.and_then(|cid| ctrls.get(&cid));

        // 1. Modo (automático/manual) antes de qualquer valor numérico.
        //    Leitura e confirmação são obrigatórias: falha do driver vira erro, não sucesso.
        if let Some(auto) = auto_info {
            apply_mode(dev, auto, prop.is_auto(), &prop.name_pt)?;
        }

        // 2. Valor numérico, somente em modo manual (ou sem controle automático).
        let write_value = auto_info.is_none() || !prop.is_auto();
        if write_value {
            apply_value(dev, value_info, prop.value, &prop.name_pt)?;
        }

        // 3. Releitura final do estado real (valor + modo).
        if let Ok(current) = dev.g_ctrl(value_info.id) {
            prop.value = current;
        }
        if let Some(auto) = auto_info {
            if let Some((manual_val, _)) = auto.mode_values()
                && let Ok(mode) = dev.g_ctrl(auto.id)
            {
                prop.current_flags = if mode == manual_val {
                    FLAG_MANUAL
                } else {
                    FLAG_AUTO
                };
            }
        } else {
            prop.current_flags = FLAG_MANUAL;
        }
        Ok(())
    }

    /// Relatório textual completo para `--diagnose` (sem abrir stream de vídeo).
    pub fn diagnose_report(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!(
            "MyWebCam v{} — diagnóstico V4L2 (Linux)\n",
            env!("CARGO_PKG_VERSION")
        ));
        out.push_str(&format!(
            "Plataforma: {} {}\n",
            std::env::consts::OS,
            std::env::consts::ARCH
        ));
        out.push_str(&format!(
            "Perfil: {}\n",
            crate::settings::resolve_settings_path().display()
        ));
        out.push_str(&format!(
            "Câmeras de captura detectadas: {}\n",
            self.devices.len()
        ));
        if self.devices.is_empty() {
            out.push_str(&format!("  {}\n", self.no_device_message()));
        }
        for (i, dev) in self.devices.iter().enumerate() {
            out.push_str(&format!(
                "\n[{}] {} — {} controles (procamp={} camctrl={})\n    caminho: {}\n    chave de perfil: {}\n",
                i,
                dev.friendly_name,
                dev.supported_count,
                dev.has_proc_amp,
                dev.has_cam_ctrl,
                self.device_paths.get(i).cloned().unwrap_or_default(),
                self.profile_key(i)
            ));
        }
        if let Some(err) = &self.open_error {
            out.push_str(&format!("\nERRO de abertura: {err}\n"));
        }
        if let Some(active) = &self.active {
            out.push_str(&format!("\nDispositivo vinculado: {}\n", active.path));
            let ctrls = self.controls.borrow();
            let mut ids: Vec<&u32> = ctrls.keys().collect();
            ids.sort();
            out.push_str("Controles V4L2 brutos do driver:\n");
            for id in ids {
                let c = &ctrls[id];
                out.push_str(&format!(
                    "  0x{:08x} {:<32} type={:<7} min={} max={} step={} def={} flags=0x{:x}{}\n",
                    c.id,
                    c.name,
                    c.type_name(),
                    c.min,
                    c.max,
                    c.step,
                    c.default_value,
                    c.flags,
                    if c.flags & V4L2_CTRL_FLAG_INACTIVE != 0 {
                        " (inativo no modo atual)"
                    } else {
                        ""
                    }
                ));
                for (v, label) in &c.menu {
                    out.push_str(&format!("      {v}: {label}\n"));
                }
            }
        }
        out.push_str("\nMapeamento lógico (UI → V4L2):\n");
        for prop in self.read_all_properties() {
            let cat = match prop.category {
                ControlCategory::ProcAmp => "ProcAmp",
                ControlCategory::CameraControl => "CameraControl",
            };
            if prop.supported {
                out.push_str(&format!(
                    "  {cat}#{:<2} {:<24} min={} max={} step={} def={} val={} modo={} {}\n",
                    prop.prop_id,
                    prop.name_pt,
                    prop.min,
                    prop.max,
                    prop.step,
                    prop.default_val,
                    prop.value,
                    if prop.is_auto() { "auto" } else { "manual" },
                    prop.formatted_value()
                ));
            } else {
                out.push_str(&format!(
                    "  {cat}#{:<2} {:<24} NÃO SUPORTADO neste dispositivo\n",
                    prop.prop_id, prop.name_pt
                ));
            }
        }
        out
    }

    /// Teste de escrita real no hardware: brilho ±1 e alternância de modos automáticos,
    /// sempre restaurando o estado original antes de retornar.
    pub fn self_test_control(&mut self) -> (bool, Vec<String>) {
        let mut log = Vec::new();
        let mut ok = true;
        if self.devices.is_empty() {
            log.push(format!("FALHA: {}", self.no_device_message()));
            return (false, log);
        }
        let mut props = self.bind_device(0);
        let name = self.devices[0].friendly_name.clone();
        log.push(format!("Dispositivo: {name}"));

        if let Some(err) = self.open_error.clone() {
            log.push(format!("FALHA: {err}"));
            return (false, log);
        }

        // --- 1. Brilho: ajuste mínimo e restauração ao valor original ---
        // A restauração só ocorre se o fluxo continuar até o fim: não há como garantir
        // reversão após interrupção abrupta (SIGKILL, queda de energia, desconexão).
        if let Some(idx) = props
            .iter()
            .position(|p| p.category == ControlCategory::ProcAmp && p.prop_id == 0 && p.supported)
        {
            let original = props[idx].value;
            let step = props[idx].step.max(1);
            let target = if original + step <= props[idx].max {
                original + step
            } else {
                original - step
            };
            props[idx].value = target;
            match self.apply_property(&mut props[idx]) {
                Ok(()) => {
                    if props[idx].value == target {
                        log.push(format!(
                            "OK   brilho {original} → {target} (confirmado pelo hardware)"
                        ));
                    } else {
                        ok = false;
                        log.push(format!(
                            "FALHA brilho: pedido {target}, hardware devolveu {}",
                            props[idx].value
                        ));
                    }
                }
                Err(err) => {
                    ok = false;
                    log.push(format!("FALHA brilho ao aplicar: {err}"));
                }
            }
            props[idx].value = original;
            match self.apply_property(&mut props[idx]) {
                Ok(()) if props[idx].value == original => {
                    log.push(format!("OK   brilho restaurado em {original}"));
                }
                Ok(()) => {
                    ok = false;
                    log.push(format!(
                        "FALHA brilho: restauração divergiu ({} ≠ {original})",
                        props[idx].value
                    ));
                }
                Err(err) => {
                    ok = false;
                    log.push(format!("FALHA ao restaurar brilho: {err}"));
                }
            }
        } else {
            log.push("PULADO: brilho não suportado por esta câmera".to_string());
        }

        // --- 2. Modos automáticos (WB e exposição): alterna e restaura ---
        for (cat, id, label) in [
            (ControlCategory::ProcAmp, 7, "Balanço de Branco"),
            (ControlCategory::CameraControl, 4, "Exposição"),
        ] {
            let Some(idx) = props
                .iter()
                .position(|p| p.category == cat && p.prop_id == id && p.supported)
            else {
                log.push(format!("PULADO: {label} não suportado"));
                continue;
            };
            if !props[idx].supports_auto() {
                log.push(format!("PULADO: {label} sem modo automático"));
                continue;
            }
            let original_auto = props[idx].is_auto();
            let original_value = props[idx].value;
            let desired_auto = !original_auto;
            props[idx].current_flags = if desired_auto { FLAG_AUTO } else { FLAG_MANUAL };
            let first = self.apply_property(&mut props[idx]);
            let reached = props[idx].is_auto();
            let toggle_ok = first.is_ok() && reached == desired_auto;
            if toggle_ok {
                log.push(format!(
                    "OK   {label}: modo {} → {}",
                    if original_auto { "auto" } else { "manual" },
                    if desired_auto { "auto" } else { "manual" }
                ));
            } else {
                ok = false;
                log.push(format!(
                    "FALHA {label}: modo não mudou para {} ({:?})",
                    if desired_auto { "auto" } else { "manual" },
                    first.err()
                ));
            }

            // Restauração do modo original (e do valor, quando manual).
            props[idx].current_flags = if original_auto {
                FLAG_AUTO
            } else {
                FLAG_MANUAL
            };
            props[idx].value = original_value;
            match self.apply_property(&mut props[idx]) {
                Ok(()) if props[idx].is_auto() == original_auto => {
                    log.push(format!(
                        "OK   {label}: modo restaurado em {}",
                        if original_auto { "auto" } else { "manual" }
                    ));
                }
                Ok(()) => {
                    ok = false;
                    log.push(format!("FALHA {label}: modo final divergente do original"));
                }
                Err(err) => {
                    ok = false;
                    log.push(format!("FALHA {label}: restauração do modo: {err}"));
                }
            }
        }

        // --- 3. Conferência final independente por releitura completa ---
        let after = self.read_all_properties();
        let brightness_after = after
            .iter()
            .find(|p| p.category == ControlCategory::ProcAmp && p.prop_id == 0)
            .map(|p| p.value);
        log.push(format!(
            "Estado final relido: brilho={:?}, exposição modo={}, WB modo={}",
            brightness_after,
            after
                .iter()
                .find(|p| p.category == ControlCategory::CameraControl && p.prop_id == 4)
                .map(|p| if p.is_auto() { "auto" } else { "manual" })
                .unwrap_or("n/d"),
            after
                .iter()
                .find(|p| p.category == ControlCategory::ProcAmp && p.prop_id == 7)
                .map(|p| if p.is_auto() { "auto" } else { "manual" })
                .unwrap_or("n/d")
        ));
        (ok, log)
    }
}

impl Default for V4l2Session {
    fn default() -> Self {
        Self::new()
    }
}

/// Monta uma `CameraProperty` a partir dos controles reais (ou `supported = false`).
#[allow(clippy::too_many_arguments)]
fn build_property(
    category: ControlCategory,
    prop_id: i32,
    is_known: bool,
    name_pt: &str,
    name_tech: &str,
    desc: &str,
    fallback: (i32, i32, i32, i32),
    mapped: Option<(&CidMap, &CtrlInfo)>,
    ctrls: &HashMap<u32, CtrlInfo>,
    state: Option<(Option<i32>, Option<bool>)>,
) -> CameraProperty {
    let display_name = |default_pt: &str, default_tech: String| {
        (
            if is_known {
                default_pt.to_string()
            } else {
                format!("Controle #{prop_id}")
            },
            if is_known {
                name_tech.to_string()
            } else {
                default_tech
            },
        )
    };
    let (name_pt_out, name_tech_out) = match category {
        ControlCategory::ProcAmp => display_name(name_pt, format!("ExtendedProcAmp_{prop_id}")),
        ControlCategory::CameraControl => {
            display_name(name_pt, format!("ExtendedCamCtrl_{prop_id}"))
        }
    };

    match mapped {
        Some((map, info)) if !info.is_disabled() => {
            let auto_info = map.auto_cid.and_then(|cid| ctrls.get(&cid));
            let mode = auto_info.and_then(|a| a.mode_values());
            // Valor e modo vêm da leitura real; se a leitura falhou, usamos o padrão do driver.
            let (read_value, read_auto) = state.unwrap_or((None, None));
            let current_value = read_value.unwrap_or(info.default_value);
            let current_flags = match (mode, read_auto) {
                (Some(_), Some(true)) => FLAG_AUTO,
                (Some(_), _) => FLAG_MANUAL,
                (None, _) => FLAG_MANUAL,
            };
            CameraProperty {
                category,
                prop_id,
                name_pt: name_pt_out,
                name_tech: name_tech_out,
                description: desc.to_string(),
                supported: true,
                min: info.min,
                max: info.max,
                step: if info.step > 0 { info.step } else { 1 },
                default_val: info.default_value,
                value: current_value,
                caps_flags: if mode.is_some() {
                    FLAG_AUTO | FLAG_MANUAL
                } else {
                    FLAG_MANUAL
                },
                current_flags,
            }
        }
        _ => CameraProperty {
            category,
            prop_id,
            name_pt: name_pt_out,
            name_tech: name_tech_out,
            description: desc.to_string(),
            supported: false,
            min: fallback.0,
            max: fallback.1,
            step: fallback.2.max(1),
            default_val: fallback.3,
            value: fallback.3,
            caps_flags: FLAG_MANUAL,
            current_flags: FLAG_MANUAL,
        },
    }
}

fn count_supported(ctrls: &HashMap<u32, CtrlInfo>) -> usize {
    CID_MAPS
        .iter()
        .filter(|m| ctrls.contains_key(&m.value_cid))
        .count()
}

/// Descobre nós de captura considerando `/dev/v4l/by-id` e `/dev/video*`.
fn discover_capture_nodes() -> Vec<CandidateNode> {
    let mut nodes: Vec<CandidateNode> = Vec::new();
    let mut seen_targets: Vec<String> = Vec::new();

    let by_id = Path::new("/dev/v4l/by-id");
    if let Ok(entries) = std::fs::read_dir(by_id) {
        let mut items: Vec<(String, String)> = entries
            .filter_map(|e| e.ok())
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().to_string();
                let path = e.path().to_string_lossy().to_string();
                let target = std::fs::canonicalize(&path)
                    .map(|t| t.to_string_lossy().to_string())
                    .unwrap_or_else(|_| path.clone());
                name.starts_with("usb-").then_some((name, target))
            })
            .collect();
        items.sort();
        for (name, target) in items {
            if seen_targets.contains(&target) {
                continue;
            }
            let path = format!("/dev/v4l/by-id/{name}");
            if !Path::new(&path).exists() {
                continue;
            }
            seen_targets.push(target);
            nodes.push(CandidateNode {
                path,
                stable_id: stable_id_from_by_id(&name),
            });
        }
    }

    // Nós sem entrada em by-id (raro) entram pelo nome do device.
    let mut plain: Vec<String> = std::fs::read_dir("/dev")
        .map(|entries| {
            entries
                .filter_map(|e| e.ok())
                .map(|e| e.file_name().to_string_lossy().to_string())
                .filter(|name| is_video_node_name(name))
                .collect()
        })
        .unwrap_or_default();
    plain.sort();
    for name in plain {
        let path = format!("/dev/{name}");
        let target = std::fs::canonicalize(&path)
            .map(|t| t.to_string_lossy().to_string())
            .unwrap_or_else(|_| path.clone());
        if seen_targets.contains(&target) {
            continue;
        }
        seen_targets.push(target);
        nodes.push(CandidateNode {
            path,
            stable_id: None,
        });
    }

    nodes
}

// ---------------------------------------------------------------------------
// Testes (TDD): contratos de ABI, tradução de IDs e regras de modo
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ioctl_request_codes_batem_com_videodev2_h() {
        // Valores canônicos de /usr/include/linux/videodev2.h em x86_64/aarch64.
        assert_eq!(size_of::<V4l2Capability>(), 104);
        assert_eq!(size_of::<V4l2QueryCtrl>(), 68);
        assert_eq!(size_of::<V4l2QueryMenu>(), 44);
        assert_eq!(size_of::<V4l2Control>(), 8);
        assert_eq!(VIDIOC_QUERYCAP, 0x8068_5600);
        assert_eq!(VIDIOC_G_CTRL, 0xc008_561b);
        assert_eq!(VIDIOC_S_CTRL, 0xc008_561c);
        assert_eq!(VIDIOC_QUERYCTRL, 0xc044_5624);
        assert_eq!(VIDIOC_QUERYMENU, 0xc02c_5625);
    }

    #[test]
    fn cids_conferem_com_lista_real_do_hardware() {
        // Saída real de `v4l2-ctl --list-ctrls-menus` na webcam Chicony do Notebook Studio.
        assert_eq!(user_cid::BRIGHTNESS, 0x0098_0900);
        assert_eq!(user_cid::CONTRAST, 0x0098_0901);
        assert_eq!(user_cid::SATURATION, 0x0098_0902);
        assert_eq!(user_cid::HUE, 0x0098_0903);
        assert_eq!(user_cid::AUTO_WHITE_BALANCE, 0x0098_090c);
        assert_eq!(user_cid::GAMMA, 0x0098_0910);
        assert_eq!(user_cid::POWER_LINE_FREQUENCY, 0x0098_0918);
        assert_eq!(user_cid::WHITE_BALANCE_TEMPERATURE, 0x0098_091a);
        assert_eq!(user_cid::SHARPNESS, 0x0098_091b);
        assert_eq!(user_cid::BACKLIGHT_COMPENSATION, 0x0098_091c);
        assert_eq!(camera_cid::EXPOSURE_AUTO, 0x009a_0901);
        assert_eq!(camera_cid::EXPOSURE_ABSOLUTE, 0x009a_0902);
    }

    #[test]
    fn ids_logicos_preservam_os_do_windows() {
        // Os IDs lógicos da UI não podem mudar: perfis e layout dependem deles.
        assert_eq!(
            cid_map(ControlCategory::ProcAmp, 7).unwrap().value_cid,
            user_cid::WHITE_BALANCE_TEMPERATURE
        );
        assert_eq!(
            cid_map(ControlCategory::ProcAmp, 13).unwrap().value_cid,
            user_cid::POWER_LINE_FREQUENCY
        );
        assert_eq!(
            cid_map(ControlCategory::CameraControl, 4)
                .unwrap()
                .value_cid,
            camera_cid::EXPOSURE_ABSOLUTE
        );
        assert_eq!(
            cid_map(ControlCategory::CameraControl, 6)
                .unwrap()
                .value_cid,
            camera_cid::FOCUS_ABSOLUTE
        );
        assert!(cid_map(ControlCategory::ProcAmp, 6).is_none());
    }

    fn ctrl(type_: u32, default_value: i32, menu: Vec<(i32, String)>) -> CtrlInfo {
        CtrlInfo {
            id: 0x009a_0901,
            name: "auto_exposure".into(),
            type_,
            min: 0,
            max: 3,
            step: 1,
            default_value,
            flags: 0,
            menu,
        }
    }

    #[test]
    fn menu_de_exposicao_da_webcam_usa_3_como_auto_e_1_como_manual() {
        // Hardware real: itens 1 (Manual) e 3 (Aperture Priority), default 3.
        let info = ctrl(
            CTRL_TYPE_MENU,
            3,
            vec![
                (1, "Manual Mode".into()),
                (3, "Aperture Priority Mode".into()),
            ],
        );
        assert_eq!(info.mode_values(), Some((1, 3)));
    }

    #[test]
    fn menu_com_auto_zero_respeita_default() {
        let info = ctrl(
            CTRL_TYPE_MENU,
            0,
            vec![
                (0, "Auto".into()),
                (1, "Manual".into()),
                (3, "Aperture".into()),
            ],
        );
        assert_eq!(info.mode_values(), Some((1, 0)));
    }

    #[test]
    fn booleano_de_wb_usa_0_manual_1_auto() {
        let info = ctrl(CTRL_TYPE_BOOLEAN, 1, Vec::new());
        assert_eq!(info.mode_values(), Some((0, 1)));
    }

    #[test]
    fn alinhamento_respeita_passo_e_limites() {
        let mut info = ctrl(CTRL_TYPE_INTEGER, 0, Vec::new());
        info.min = -64;
        info.max = 64;
        info.step = 2;
        // A grade começa em `min`: -63 cai para -64, -62 permanece -62.
        assert_eq!(info.align(-63), -64);
        assert_eq!(info.align(-62), -62);
        assert_eq!(info.align(999), 64);
        assert_eq!(info.align(-999), -64);
    }

    #[test]
    fn stable_id_remove_sufixo_de_indice() {
        assert_eq!(
            stable_id_from_by_id("usb-Chicony_Electronics_Co._Ltd._HD_WebCam-video-index0")
                .as_deref(),
            Some("usb-Chicony_Electronics_Co._Ltd._HD_WebCam")
        );
        assert_eq!(
            stable_id_from_by_id("usb-Chicony_Electronics_Co._Ltd._HD_WebCam-video-index1")
                .as_deref(),
            Some("usb-Chicony_Electronics_Co._Ltd._HD_WebCam")
        );
        assert_eq!(stable_id_from_by_id("").as_deref(), None);
    }

    #[test]
    fn cameras_homonimas_recebem_sufixos_distintos() {
        let mut ids = vec![
            "a".to_string(),
            "a".to_string(),
            "a".to_string(),
            "b".to_string(),
        ];
        dedupe_stable_ids(&mut ids);
        assert_eq!(ids, vec!["a", "a#2", "a#3", "b"]);
    }

    #[test]
    fn nomes_de_no_video_sao_reconhecidos() {
        assert!(is_video_node_name("video0"));
        assert!(is_video_node_name("video12"));
        assert!(!is_video_node_name("video"));
        assert!(!is_video_node_name("videox"));
        assert!(!is_video_node_name("media0"));
    }

    #[test]
    fn controle_ausente_nao_finge_suporte() {
        // Sem controles (nenhuma câmera vinculada) tudo deve vir como NÃO suportado.
        let session = V4l2Session::new();
        for prop in session.read_all_properties() {
            assert!(
                !prop.supported,
                "{} não pode aparecer como suportado",
                prop.name_pt
            );
            assert_eq!(prop.formatted_value(), "N/D");
        }
    }

    #[test]
    fn aplicar_em_controle_nao_suportado_retorna_erro() {
        let session = V4l2Session::new();
        let mut prop = session
            .read_all_properties()
            .into_iter()
            .find(|p| p.category == ControlCategory::ProcAmp && p.prop_id == 0)
            .expect("brilho deve estar listado mesmo sem câmera");
        assert!(!prop.supported);
        let err = session.apply_property(&mut prop).unwrap_err();
        assert!(
            err.contains("não é suportado"),
            "mensagem inesperada: {err}"
        );
    }

    // -----------------------------------------------------------------------
    // Achado 2: leitura de modo/valor NUNCA pode fingir sucesso
    // -----------------------------------------------------------------------

    /// IO falso com leituras programadas em ordem (a última se repete) e escritas registradas.
    #[derive(Default)]
    struct FakeIo {
        reads: RefCell<Vec<Result<i32, String>>>,
        writes: RefCell<Vec<(u32, i32)>>,
    }

    impl FakeIo {
        fn with_reads(reads: Vec<Result<i32, String>>) -> Self {
            Self {
                reads: RefCell::new(reads),
                writes: RefCell::new(Vec::new()),
            }
        }

        fn writes(&self) -> Vec<(u32, i32)> {
            self.writes.borrow().clone()
        }
    }

    impl CtrlIo for FakeIo {
        fn read_ctrl(&self, _id: u32) -> Result<i32, String> {
            let mut reads = self.reads.borrow_mut();
            match reads.len() {
                0 => Err("nenhuma leitura programada".to_string()),
                1 => reads[0].clone(),
                _ => Ok(reads.remove(0)?),
            }
        }

        fn write_ctrl(&self, id: u32, value: i32) -> Result<(), String> {
            self.writes.borrow_mut().push((id, value));
            Ok(())
        }
    }

    /// `auto_exposure` real: menu 1 = Manual, 3 = Aperture Priority (padrão).
    fn auto_menu() -> CtrlInfo {
        ctrl(
            CTRL_TYPE_MENU,
            3,
            vec![
                (1, "Manual Mode".into()),
                (3, "Aperture Priority Mode".into()),
            ],
        )
    }

    fn integer_ctrl() -> CtrlInfo {
        let mut info = ctrl(CTRL_TYPE_INTEGER, 0, Vec::new());
        info.id = 0x009a_0902;
        info.min = 0;
        info.max = 2047;
        info.step = 1;
        info
    }

    #[test]
    fn falha_ao_ler_modo_atual_retorna_erro_e_nao_escreve() {
        let io = FakeIo::with_reads(vec![Err("EIO simulado".into())]);
        let err = apply_mode(&io, &auto_menu(), false, "Exposição").unwrap_err();
        assert!(
            err.contains("falha ao ler o modo"),
            "mensagem inesperada: {err}"
        );
        assert!(
            io.writes().is_empty(),
            "não pode escrever modo quando a leitura falhou"
        );
    }

    #[test]
    fn modo_escrito_exige_confirmacao_por_releitura() {
        // leitura 1: modo atual = auto (3); leitura 2: confirmação = manual (1).
        let io = FakeIo::with_reads(vec![Ok(3), Ok(1)]);
        apply_mode(&io, &auto_menu(), false, "Exposição").expect("modo deveria ser confirmado");
        assert_eq!(io.writes(), vec![(0x009a_0901, 1)]);
    }

    #[test]
    fn modo_nao_confirmado_pelo_hardware_retorna_erro() {
        // Escreve manual (1) mas o hardware continua respondendo auto (3).
        let io = FakeIo::with_reads(vec![Ok(3), Ok(3)]);
        let err = apply_mode(&io, &auto_menu(), false, "Exposição").unwrap_err();
        assert!(
            err.contains("modo não confirmado"),
            "mensagem inesperada: {err}"
        );
    }

    #[test]
    fn modo_ja_no_alvo_nao_reescreve() {
        let io = FakeIo::with_reads(vec![Ok(1)]);
        apply_mode(&io, &auto_menu(), false, "Exposição").expect("sem escrita necessária");
        assert!(io.writes().is_empty());
    }

    #[test]
    fn somente_leitura_com_falha_de_leitura_nao_finge_sucesso() {
        let mut info = integer_ctrl();
        info.flags = V4L2_CTRL_FLAG_READ_ONLY;
        let io = FakeIo::with_reads(vec![Err("EIO simulado".into())]);
        let err = apply_value(&io, &info, 7, "Exposição").unwrap_err();
        assert!(err.contains("falha ao ler"), "mensagem inesperada: {err}");
        assert!(io.writes().is_empty());
    }

    #[test]
    fn somente_leitura_com_valor_igual_nao_escreve_e_aceita() {
        let mut info = integer_ctrl();
        info.flags = V4L2_CTRL_FLAG_READ_ONLY;
        let io = FakeIo::with_reads(vec![Ok(5)]);
        assert_eq!(apply_value(&io, &info, 5, "Exposição"), Ok(5));
        assert!(io.writes().is_empty());
    }

    #[test]
    fn somente_leitura_com_valor_diferente_retorna_erro() {
        let mut info = integer_ctrl();
        info.flags = V4L2_CTRL_FLAG_READ_ONLY;
        let io = FakeIo::with_reads(vec![Ok(5)]);
        let err = apply_value(&io, &info, 9, "Exposição").unwrap_err();
        assert!(
            err.contains("somente leitura"),
            "mensagem inesperada: {err}"
        );
    }

    #[test]
    fn escalar_divergente_no_readback_retorna_erro() {
        // escrita aceita, mas o hardware responde 10 em vez de 7.
        let io = FakeIo::with_reads(vec![Ok(10)]);
        let err = apply_value(&io, &integer_ctrl(), 7, "Exposição").unwrap_err();
        assert!(
            err.contains("hardware respondeu"),
            "mensagem inesperada: {err}"
        );
    }

    // -----------------------------------------------------------------------
    // Achado 3: chave de perfil única mesmo com 3+ câmeras idênticas
    // -----------------------------------------------------------------------

    #[test]
    fn tres_cameras_com_mesmo_by_id_e_mesmo_barramento_nao_colidem() {
        // Cenário real: dois nós de captura da MESMA webcam USB (by-id com índices
        // diferentes que colapsam no mesmo base) compartilham o mesmo `bus_info`.
        let mut keys: Vec<String> = Vec::new();
        for _ in 0..3 {
            keys.push(unique_profile_key("usb-Cam", "usb-0000:00:14.0-1", &keys));
        }
        assert_eq!(
            keys,
            vec![
                "linux:usb-Cam",
                "linux:usb-Cam@usb-0000:00:14.0-1",
                "linux:usb-Cam@usb-0000:00:14.0-1#2",
            ]
        );
        let unicos: std::collections::HashSet<_> = keys.iter().collect();
        assert_eq!(
            unicos.len(),
            keys.len(),
            "chaves de perfil devem ser únicas"
        );
    }

    #[test]
    fn barramentos_diferentes_nao_recebem_sufixo_de_indice() {
        let primeiro = unique_profile_key("usb-Cam", "usb-1", &[]);
        let segundo = unique_profile_key("usb-Cam", "usb-2", std::slice::from_ref(&primeiro));
        assert_eq!(
            vec![primeiro, segundo],
            vec!["linux:usb-Cam", "linux:usb-Cam@usb-2"],
            "só a colisão de identidade deve ser desambiguada"
        );
    }

    #[test]
    fn chave_sem_colisao_permanece_estavel() {
        let keys = vec!["linux:outra".to_string()];
        assert_eq!(
            unique_profile_key("usb-Cam", "usb-1", &keys),
            "linux:usb-Cam"
        );
        assert_eq!(unique_profile_key("usb-Cam", "usb-1", &[]), "linux:usb-Cam");
    }

    // -----------------------------------------------------------------------
    // Achado 6: arquitetura com codificação _IOC verificada
    // -----------------------------------------------------------------------

    #[test]
    fn arquitetura_alvo_tem_codificacao_ioctl_verificada() {
        assert!(
            matches!(std::env::consts::ARCH, "x86_64" | "aarch64"),
            "arquitetura {} não tem codificação _IOC verificada (ver compile_error no topo)",
            std::env::consts::ARCH
        );
    }
}
