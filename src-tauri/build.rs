fn main() {
    // Windows: the icon and the version shown by Explorer.
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("icons/icon.ico").set("ProductName", "GH Finishline Tracker").set("FileDescription", "GH Finishline Tracker");
        if let Err(e) = res.compile() {
            println!("cargo:warning=no icon in the program file: {e}");
        }
    }
}
