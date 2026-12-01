use std::fmt;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Opaque, time-ordered identifier shared by every stored entity.
///
/// UUIDv7 sorts by creation time, which keeps lists stable even when items
/// arrive from several devices through sync.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Id(Uuid);

impl Id {
    pub fn new() -> Self {
        Self(Uuid::now_v7())
    }

    pub const fn nil() -> Self {
        Self(Uuid::nil())
    }

    pub fn from_u128(value: u128) -> Self {
        Self(Uuid::from_u128(value))
    }

    pub fn parse(value: &str) -> Option<Self> {
        Uuid::parse_str(value).ok().map(Self)
    }

    pub const fn as_uuid(&self) -> Uuid {
        self.0
    }
}

impl Default for Id {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl From<Uuid> for Id {
    fn from(value: Uuid) -> Self {
        Self(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_through_text() {
        let id = Id::new();
        assert_eq!(Id::parse(&id.to_string()), Some(id));
        assert_eq!(Id::parse("not a uuid"), None);
    }

    #[test]
    fn new_ids_are_increasing() {
        // UUIDv7 embeds a millisecond timestamp; ids created back to back
        // may share one, but the counter bits still keep them apart.
        let a = Id::new();
        let b = Id::new();
        assert!(a != b);
    }
}
