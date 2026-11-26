//! Script de build para embutir o ícone oficial (`assets/icon.ico`) e metadados
//! de versão do Windows no executável final do MyWebCam.

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=assets/icon_64.rgba");

    #[cfg(target_os = "windows")]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set("ProductName", "MyWebCam");
        res.set(
            "FileDescription",
            "MyWebCam — Controle direto e perfis salvos para webcams",
        );
        res.set("OriginalFilename", "MyWebCam.exe");
        res.set(
            "LegalCopyright",
            "Copyright (c) 2026 Gabriel Subtil (@subtil) - MIT",
        );
        res.compile()
            .expect("Falha ao compilar recursos e ícone do executável Windows");
    }
}
