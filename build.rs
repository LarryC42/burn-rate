fn main() {
    #[cfg(windows)]
    {
        let mut res = winres::WindowsResource::new();
        res.set_icon("burn-rate.ico");
        if let Err(e) = res.compile() {
            eprintln!("cargo:warning=Failed to embed icon: {e}");
        }
    }
}