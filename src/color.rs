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

/// `--color auto|always|never`, plus the `NO_COLOR` convention.
pub fn enabled(mode: &str, is_tty: bool) -> bool {
    match mode {
        "always" => true,
        "never" => false,
        _ => is_tty && std::env::var_os("NO_COLOR").is_none(),
    }
}
