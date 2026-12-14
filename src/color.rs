//! ANSI colour handling, deliberately tiny.

#[derive(Clone, Copy)]
pub struct Palette {
    pub on: bool,
}

impl Palette {
    pub fn new(on: bool) -> Self {
        Palette { on }
    }

    fn wrap(&self, code: &str, text: &str) -> String {
        if self.on {
            format!("\x1b[{code}m{text}\x1b[0m")
        } else {
            text.to_string()
        }
    }

    pub fn dim(&self, text: &str) -> String {
        self.wrap("2", text)
    }
    pub fn bold(&self, text: &str) -> String {
        self.wrap("1", text)
    }
    pub fn red(&self, text: &str) -> String {
        self.wrap("31", text)
    }
    pub fn green(&self, text: &str) -> String {
        self.wrap("32", text)
    }
    pub fn yellow(&self, text: &str) -> String {
        self.wrap("33", text)
    }
    pub fn blue(&self, text: &str) -> String {
        self.wrap("34", text)
    }
    pub fn cyan(&self, text: &str) -> String {
        self.wrap("36", text)
    }
}

/// Ask the Windows console to interpret ANSI escapes.
///
/// Windows Terminal does this for free, but the legacy conhost that ships with
/// Windows 10 needs `ENABLE_VIRTUAL_TERMINAL_PROCESSING` set explicitly, and
/// Rust's std never sets it. Declared by hand so we keep the zero-dependency
/// promise instead of pulling in `windows-sys`.
#[cfg(windows)]
fn enable_virtual_terminal() -> bool {
    use std::ffi::c_void;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetStdHandle(which: u32) -> *mut c_void;
        fn GetConsoleMode(handle: *mut c_void, mode: *mut u32) -> i32;
        fn SetConsoleMode(handle: *mut c_void, mode: u32) -> i32;
    }

    const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;
    const ENABLE_VIRTUAL_TERMINAL_PROCESSING: u32 = 0x0004;

    unsafe {
        let handle = GetStdHandle(STD_OUTPUT_HANDLE);
        let mut mode: u32 = 0;
        if GetConsoleMode(handle, &mut mode) == 0 {
            return false;
        }
        SetConsoleMode(handle, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING) != 0
    }
}

#[cfg(not(windows))]
fn enable_virtual_terminal() -> bool {
    true
}

/// `--color auto|always|never`, plus the `NO_COLOR` convention.
pub fn enabled(mode: &str, is_tty: bool) -> bool {
    match mode {
        "always" => true,
        "never" => false,
        // A terminal that cannot render escapes gets plain text, not garbage.
        _ => is_tty && std::env::var_os("NO_COLOR").is_none() && enable_virtual_terminal(),
    }
}
