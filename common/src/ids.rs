use serde::{Deserialize, Serialize};

/// Read from `/etc/machine-id` on the device, so it survives reinstalls of
/// the client binary and needs no provisioning step.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String")]
pub struct ClientId(String);

impl ClientId {
    /// Accepts the 32 lowercase hex characters `/etc/machine-id` contains.
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        let hex = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
        (raw.len() == 32 && raw.bytes().all(hex)).then(|| Self(raw.to_owned()))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for ClientId {
    type Error = &'static str;

    fn try_from(raw: String) -> Result<Self, Self::Error> {
        Self::parse(&raw).ok_or("client id must be 32 lowercase hex characters")
    }
}

/// Changes on every client process start. Lets the server tell a reconnect
/// from a restart, and scopes log sequence numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct BootId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ZoneId(pub u32);

/// One running cast target, such as the Spotify Connect device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct SourceId(pub u32);

/// One continuous broadcast from one source. A new track on the same source
/// keeps the stream; switching source or format starts a new one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct StreamId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Version {
    pub major: u16,
    pub minor: u16,
    pub patch: u16,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_id_is_32_lowercase_hex() {
        assert!(ClientId::parse("b0c00000000000000000000000000001").is_some());
        for bad in [
            "",
            "b0c0000000000000000000000000001",
            "b0c000000000000000000000000000001",
            "B0C00000000000000000000000000001",
            "g0c00000000000000000000000000001",
        ] {
            assert!(ClientId::parse(bad).is_none(), "{bad:?} accepted");
        }
    }
}
