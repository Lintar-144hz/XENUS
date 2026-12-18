//! XENUS Rlib: a small, dependency-free X11 protocol core and native transport.
//!
//! Stages 1–4 implement packet encoding/decoding, a Unix-domain-socket
//! connection with Xauthority authentication, LSBFirst setup validation,
//! BIG-REQUESTS negotiation, resource, window, event, atom, and property
//! management, and the core keyboard, pointer, focus, and grab input system.
//! Stage 5 adds typed graphics contexts, pixmaps, images, visuals/colors,
//! drawing, core fonts, and SHAPE negotiation.
//! C ABI and application migration remain in later stages.
//! Protocol and transport contracts are documented in `PROTOCOL.md` and the
//! module docs.
//!
//! The protocol types in this crate are the wire types, not Xlib's C
//! `XEvent` ABI.  Any C adapter added later must convert explicitly.

#![forbid(unsafe_code)]

pub mod client;
pub mod connection;
pub mod error;
pub mod events;
pub mod extensions;
pub mod graphics;
pub mod input;
pub mod protocol;
pub mod resource;
