fn main() {
    println!("cargo:rerun-if-changed=lang");
    // Переводы вшиваются в программу, лишних файлов рядом с ней нет.
    let how = slint_build::CompilerConfiguration::new().with_bundled_translations("lang").with_default_translation_context(slint_build::DefaultTranslationContext::None);
    slint_build::compile_with_config("ui/app.slint", how).unwrap();
    if std::env::var("CARGO_CFG_WINDOWS").is_ok() {
        let mut r = winresource::WindowsResource::new();
        r.set_icon("assets/icon.ico");
        // Эту подпись показывают диспетчер задач и свойства файла.
        r.set("ProductName", "Lullaby SC").set("FileDescription", "Lullaby SC, a SoundCloud player");
        // Без иконки программа тоже работает, поэтому сборку это не останавливает.
        if let Err(e) = r.compile() { println!("cargo:warning=иконка не вшита: {e}"); }
    }
}
