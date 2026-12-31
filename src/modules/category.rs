#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Category {
    App,
    Misc,
    Render,
    Other,
    Web,
}

impl Category {
    pub fn name(self) -> &'static str {
        match self {
            Self::App => "App",
            Self::Misc => "Misc",
            Self::Render => "Render",
            Self::Other => "Other",
            Self::Web => "Web",
        }
    }
}
