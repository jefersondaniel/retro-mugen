//! [`Origin`] and [`Support`]: where an item comes from and how far the engine supports it, and
//! the Starlight badge each is shown with (docs/WRITING.md, "Badges").

/// Where a controller, trigger or key comes from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Origin {
    /// M.U.G.E.N 1.1.
    Mugen,
    /// An Ikemen-GO extra the engine accepts.
    IkemenGo,
    /// The engine's own.
    RetroMugen,
}

impl Origin {
    /// Reads `1.1`, `Ikemen-GO` or `retro-mugen`, whatever its case.
    pub fn from_text(written: &str) -> Option<Self> {
        match written.trim().to_ascii_lowercase().as_str() {
            "1.1" => Some(Self::Mugen),
            "ikemen-go" => Some(Self::IkemenGo),
            "retro-mugen" => Some(Self::RetroMugen),
            _ => None,
        }
    }

    pub fn badge(self) -> &'static str {
        match self {
            Self::Mugen => r#"<Badge text="1.1" variant="note" />"#,
            Self::IkemenGo => r#"<Badge text="Ikemen-GO" variant="caution" />"#,
            Self::RetroMugen => r#"<Badge text="retro-mugen" variant="tip" />"#,
        }
    }
}

/// How far the engine supports an item.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Support {
    Full,
    Partial,
    /// Read, so a character that writes it loads, but it does nothing.
    Ignored,
}

impl Support {
    /// Reads `full`, `partial` or `ignored`, whatever its case.
    pub fn from_text(written: &str) -> Option<Self> {
        match written.trim().to_ascii_lowercase().as_str() {
            "full" => Some(Self::Full),
            "partial" => Some(Self::Partial),
            "ignored" => Some(Self::Ignored),
            _ => None,
        }
    }

    pub fn badge(self) -> &'static str {
        match self {
            Self::Full => r#"<Badge text="Full" variant="success" />"#,
            Self::Partial => r#"<Badge text="Partial" variant="caution" />"#,
            Self::Ignored => r#"<Badge text="Ignored" variant="danger" />"#,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origin_and_support_read_whatever_their_case() {
        assert_eq!(Origin::from_text(" ikemen-go "), Some(Origin::IkemenGo));
        assert_eq!(Origin::from_text("1.1"), Some(Origin::Mugen));
        assert_eq!(Origin::from_text("Retro-Mugen"), Some(Origin::RetroMugen));
        assert_eq!(Origin::from_text("1.0"), None);
        assert_eq!(Support::from_text("Partial"), Some(Support::Partial));
        assert_eq!(Support::from_text("none"), None);
    }
}
