use std::fmt::Write;

fn main() {
    println!("cargo:rerun-if-changed=../calculatrice/bin/TITURBO.8xp");
    assert!(std::path::Path::new("../calculatrice/bin/TITURBO.8xp").exists(), "TITURBO n'est pas fabrique : lancer calculatrice/fabriquer.sh");
    println!("cargo:rerun-if-changed=langues");
    // une langue = un dossier `langues/CODE/LC_MESSAGES`, rien d'autre a declarer
    let mut l = "pub const FICHIERS: &[(&str, &str)] = &[\n".to_string();
    let mut codes: Vec<_> = std::fs::read_dir("langues").unwrap().map(|d| d.unwrap()).filter(|d| d.path().is_dir()).map(|d| d.file_name().into_string().unwrap()).collect();
    codes.sort();
    for c in codes {
        let f = std::fs::canonicalize(format!("langues/{c}/LC_MESSAGES/ti-screen-turbo-app.po")).unwrap();
        writeln!(l, "({c:?}, include_str!({f:?})),").unwrap();
    }
    std::fs::write(std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("langues.rs"), l + "];").unwrap();
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").unwrap() == "windows" {
        winresource::WindowsResource::new().set_icon("../installateur/icone.ico").set("ProductName", "TI-SCREEN-TURBO").set("LegalCopyright", "© 2026 Alexandre TOMAS, GPL-3.0").compile().unwrap();
    }
    println!("cargo:rerun-if-changed=../installateur/icone.ico");
    let c = slint_build::CompilerConfiguration::new()
        .with_style("fluent".into())
        .with_bundled_translations("langues")
        .with_default_translation_context(slint_build::DefaultTranslationContext::None);
    slint_build::compile_with_config("ui/app.slint", c).unwrap();
}
