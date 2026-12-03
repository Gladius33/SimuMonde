//! Historical weather is presentation metadata, not a movement modifier.
//! Save adapters can opt in to restoring it separately from navigation state.

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Weather {
    #[default]
    Clear,
    Cloudy,
    Rain,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnknownWeather;

impl Weather {
    pub fn historical_label(self) -> &'static str {
        match self {
            Self::Clear => "clair",
            Self::Cloudy => "nuageux",
            Self::Rain => "pluie",
        }
    }

    /// The reference defaults missing or invalid saved labels to clear. This
    /// is distinct from a live command, which rejects an invalid label.
    pub fn from_saved_label(label: Option<&str>) -> Self {
        label
            .and_then(|value| value.parse().ok())
            .unwrap_or_default()
    }
}

impl std::str::FromStr for Weather {
    type Err = UnknownWeather;

    fn from_str(label: &str) -> Result<Self, Self::Err> {
        match label {
            "clair" => Ok(Self::Clear),
            "nuageux" => Ok(Self::Cloudy),
            "pluie" => Ok(Self::Rain),
            _ => Err(UnknownWeather),
        }
    }
}
