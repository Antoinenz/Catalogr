fn main() {
    println!("cargo:rerun-if-changed=../../assets/icon.ico");
    // The icon in the .exe, for Explorer and the taskbar. GPUI looks for number 1 for its windows.
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon_with_id("../../assets/icon.ico", "1");
        res.set("ProductName", "Catalogr");
        res.set("FileDescription", "Catalogr");
        res.set("LegalCopyright", "© 2026 Antoine Rossi");
        res.compile().expect("Windows resources");
    }
}
