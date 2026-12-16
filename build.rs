fn main() {
    println!("cargo:rerun-if-changed=ui");
    slint_build::compile("ui/app.slint").expect("Echec de compilation de l'interface Slint");

    #[cfg(target_os = "windows")]
    {
        let mut res = winresource::WindowsResource::new();
        res.set("ProductName", "App Controle");
        res.set("FileDescription", "Controle et correction rapide de fichiers texte");
        res.set("CompanyName", "App Controle Local");
        res.set("OriginalFilename", "app_controle.exe");
        res.set("LegalCopyright", "2026");
        if let Err(err) = res.compile() {
            println!("cargo:warning=winresource compile skipped: {err}");
        }
    }
}
