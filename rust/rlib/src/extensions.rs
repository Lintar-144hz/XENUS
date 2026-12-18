//! Extension discovery and minimal negotiation state.
//!
//! XENUS only uses a small, explicit set of extensions.  Queries are cached
//! per extension name so negotiation is performed once on a connection.
//! XKB support is intentionally limited to availability/version discovery;
//! XENUS continues to use the core keyboard mapping protocol for input.

use std::collections::HashMap;

use crate::protocol::reply::QueryExtensionReply;

/// Server XKB version reported by `XkbUseExtension`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct XkbVersion {
    pub major: u16,
    pub minor: u16,
}

/// Result of minimal XKB negotiation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum XkbSupport {
    /// The extension exists, but the server rejected `XkbUseExtension`.
    Unsupported,
    /// The extension accepted the requested protocol version.
    Supported(XkbVersion),
}

#[derive(Debug, Default)]
pub(crate) struct ExtensionRegistry {
    queries: HashMap<Vec<u8>, QueryExtensionReply>,
    pub(crate) xkb: Option<Option<XkbSupport>>,
}

impl ExtensionRegistry {
    pub(crate) fn get(&self, name: &[u8]) -> Option<QueryExtensionReply> {
        self.queries.get(name).copied()
    }

    pub(crate) fn insert(&mut self, name: &[u8], reply: QueryExtensionReply) {
        // Bound attacker/server-driven names: a client can query arbitrary
        // extension names, and only the first 64 distinct names are retained.
        if self.queries.len() < 64 || self.queries.contains_key(name) {
            self.queries.insert(name.to_vec(), reply);
        }
    }
}
