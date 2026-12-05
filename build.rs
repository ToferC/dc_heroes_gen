use static_files::resource_dir;

fn main() -> std::io::Result<()> {
    // Templates and translations are compiled in too.
    println!("cargo:rerun-if-changed=templates");
    println!("cargo:rerun-if-changed=i18n");
    resource_dir("./static").build()
}
