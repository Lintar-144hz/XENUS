//! Local Unix `DISPLAY` parsing.

use std::fmt;
use std::path::PathBuf;
use std::str::FromStr;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DisplayError {
    MissingEnvironment,
    NotUnicode,
    InvalidSyntax { input: String, reason: &'static str },
    Unsupported { input: String, reason: &'static str },
    OutOfRange { input: String },
}

impl fmt::Display for DisplayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingEnvironment => f.write_str("DISPLAY is not set"),
            Self::NotUnicode => f.write_str("DISPLAY is not valid Unicode"),
            Self::InvalidSyntax { input, reason } => {
                write!(f, "invalid DISPLAY {input:?}: {reason}")
            }
            Self::Unsupported { input, reason } => {
                write!(f, "unsupported DISPLAY {input:?}: {reason}")
            }
            Self::OutOfRange { input } => write!(f, "DISPLAY number out of range: {input:?}"),
        }
    }
}

impl std::error::Error for DisplayError {}

/// A local Unix-domain X11 display address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Display {
    pub number: u16,
    pub screen: u16,
}

impl Display {
    pub fn parse(name: &str) -> Result<Self, DisplayError> {
        if name.is_empty() || name.chars().any(char::is_whitespace) {
            return Err(DisplayError::InvalidSyntax {
                input: name.to_owned(),
                reason: "empty or contains whitespace",
            });
        }
        if name.matches(':').count() != 1 {
            return Err(DisplayError::InvalidSyntax {
                input: name.to_owned(),
                reason: "expected exactly one ':'",
            });
        }
        let (prefix, tail) = name.split_once(':').expect("colon checked");
        validate_prefix(name, prefix)?;

        let (number_str, screen_str) = match tail.split_once('.') {
            Some((number, screen)) => {
                if screen.contains('.') {
                    return Err(DisplayError::InvalidSyntax {
                        input: name.to_owned(),
                        reason: "multiple screen separators",
                    });
                }
                (number, Some(screen))
            }
            None => (tail, None),
        };
        let number = parse_decimal_u16(name, number_str)?;
        let screen = match screen_str {
            Some(s) => parse_decimal_u16(name, s)?,
            None => 0,
        };
        Ok(Self { number, screen })
    }

    pub fn from_env() -> Result<Self, DisplayError> {
        let value = std::env::var_os("DISPLAY").ok_or(DisplayError::MissingEnvironment)?;
        let value = value.to_str().ok_or(DisplayError::NotUnicode)?;
        Self::parse(value)
    }

    pub fn socket_path(&self) -> PathBuf {
        PathBuf::from(format!("/tmp/.X11-unix/X{}", self.number))
    }

    /// Linux abstract-namespace socket name (without the leading NUL byte).
    pub fn abstract_socket_name(&self) -> Vec<u8> {
        format!("/tmp/.X11-unix/X{}", self.number).into_bytes()
    }
}

impl fmt::Display for Display {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, ":{}.{}", self.number, self.screen)
    }
}

impl FromStr for Display {
    type Err = DisplayError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

fn validate_prefix(input: &str, prefix: &str) -> Result<(), DisplayError> {
    if prefix.is_empty() || prefix == "unix" || prefix == "unix/" {
        return Ok(());
    }
    if let Some((protocol, host)) = prefix.split_once('/') {
        if protocol != "unix" {
            return Err(DisplayError::Unsupported {
                input: input.to_owned(),
                reason: "only Unix-domain displays are supported",
            });
        }
        if !host.is_empty() {
            return Err(DisplayError::Unsupported {
                input: input.to_owned(),
                reason: "remote Unix displays are not supported",
            });
        }
        return Err(DisplayError::InvalidSyntax {
            input: input.to_owned(),
            reason: "malformed Unix display prefix",
        });
    }
    Err(DisplayError::Unsupported {
        input: input.to_owned(),
        reason: "only local Unix-domain displays are supported",
    })
}

fn parse_decimal_u16(input: &str, value: &str) -> Result<u16, DisplayError> {
    if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
        return Err(DisplayError::InvalidSyntax {
            input: input.to_owned(),
            reason: "display and screen must be decimal digits",
        });
    }
    value.parse::<u16>().map_err(|_| DisplayError::OutOfRange {
        input: input.to_owned(),
    })
}
