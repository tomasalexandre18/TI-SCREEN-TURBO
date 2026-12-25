fn main() {
    println!("cargo:rerun-if-changed=../calculatrice/bin/TITURBO.8xp");
    let c = slint_build::CompilerConfiguration::new().with_style("fluent".into());
    slint_build::compile_with_config("ui/app.slint", c).unwrap();
}
