//! Bounded X11 connection setup response parsing.

use std::fmt;

pub const MAX_SETUP_RESPONSE_BYTES: usize = 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SetupError {
    Rejected { reason: String },
    AuthenticationRequired { reason: String },
    ByteOrderMismatch,
    InvalidPacket { reason: &'static str },
}

impl fmt::Display for SetupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Rejected { reason } => write!(f, "X11 setup rejected: {reason}"),
            Self::AuthenticationRequired { reason } => {
                write!(f, "X11 authentication required: {reason}")
            }
            Self::ByteOrderMismatch => {
                f.write_str("X11 server did not honor requested LSBFirst byte order")
            }
            Self::InvalidPacket { reason } => write!(f, "invalid X11 setup response: {reason}"),
        }
    }
}

impl std::error::Error for SetupError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageByteOrder {
    LsbFirst,
    MsbFirst,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BitmapBitOrder {
    LeastSignificant,
    MostSignificant,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PixmapFormat {
    pub depth: u8,
    pub bits_per_pixel: u8,
    pub scanline_pad: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisualInfo {
    pub visual_id: u32,
    pub class: u8,
    pub bits_per_rgb_value: u8,
    pub colormap_entries: u16,
    pub red_mask: u32,
    pub green_mask: u32,
    pub blue_mask: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DepthInfo {
    pub depth: u8,
    pub visuals: Vec<VisualInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenInfo {
    pub root: u32,
    pub colormap: u32,
    pub white_pixel: u32,
    pub black_pixel: u32,
    pub input_mask: u32,
    pub width_pixels: u16,
    pub height_pixels: u16,
    pub width_mm: u16,
    pub height_mm: u16,
    pub min_installed_maps: u16,
    pub max_installed_maps: u16,
    pub root_visual: u32,
    pub backing_stores: u8,
    pub save_under: bool,
    pub root_depth: u8,
    pub allowed_depths: Vec<DepthInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetupInfo {
    pub protocol_major_version: u16,
    pub protocol_minor_version: u16,
    pub release_number: u32,
    pub resource_id_base: u32,
    pub resource_id_mask: u32,
    pub motion_buffer_size: u32,
    pub vendor: String,
    pub maximum_request_length: u16,
    pub screens: Vec<ScreenInfo>,
    pub formats: Vec<PixmapFormat>,
    pub image_byte_order: ImageByteOrder,
    pub bitmap_bit_order: BitmapBitOrder,
    pub scanline_unit: u8,
    pub scanline_pad: u8,
    pub min_keycode: u8,
    pub max_keycode: u8,
}

struct SetupReader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> SetupReader<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    fn remaining(&self) -> usize {
        self.buf.len() - self.pos
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], SetupError> {
        let end = self
            .pos
            .checked_add(n)
            .ok_or(SetupError::InvalidPacket {
                reason: "setup field length overflow",
            })?;
        if end > self.buf.len() {
            return Err(SetupError::InvalidPacket {
                reason: "truncated setup field",
            });
        }
        let value = &self.buf[self.pos..end];
        self.pos = end;
        Ok(value)
    }

    fn skip(&mut self, n: usize) -> Result<(), SetupError> {
        self.take(n)?;
        Ok(())
    }

    fn u8(&mut self) -> Result<u8, SetupError> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> Result<u16, SetupError> {
        let b = self.take(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    fn u32(&mut self) -> Result<u32, SetupError> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
}

pub fn parse_setup_response(packet: &[u8]) -> Result<SetupInfo, SetupError> {
    if packet.len() < 8 {
        return Err(SetupError::InvalidPacket {
            reason: "setup response shorter than prefix",
        });
    }
    if packet.len() > MAX_SETUP_RESPONSE_BYTES {
        return Err(SetupError::InvalidPacket {
            reason: "setup response exceeds size limit",
        });
    }

    let status = packet[0];
    let major_le = u16::from_le_bytes([packet[2], packet[3]]);
    let major_be = u16::from_be_bytes([packet[2], packet[3]]);
    if major_le != 11 {
        if major_be == 11 {
            return Err(SetupError::ByteOrderMismatch);
        }
        return Err(SetupError::InvalidPacket {
            reason: "unsupported protocol major version",
        });
    }
    let minor = u16::from_le_bytes([packet[4], packet[5]]);
    let additional_words = u16::from_le_bytes([packet[6], packet[7]]);
    let additional = usize::from(additional_words)
        .checked_mul(4)
        .ok_or(SetupError::InvalidPacket {
            reason: "setup length overflow",
        })?;
    let expected = 8usize
        .checked_add(additional)
        .ok_or(SetupError::InvalidPacket {
            reason: "setup length overflow",
        })?;
    if expected > MAX_SETUP_RESPONSE_BYTES {
        return Err(SetupError::InvalidPacket {
            reason: "setup response exceeds size limit",
        });
    }
    if packet.len() != expected {
        return Err(SetupError::InvalidPacket {
            reason: "setup response length mismatch",
        });
    }

    match status {
        0 | 2 => {
            let reason_len = usize::from(packet[1]);
            let end = 8usize
                .checked_add(reason_len)
                .ok_or(SetupError::InvalidPacket {
                    reason: "setup reason length overflow",
                })?;
            if end > packet.len() {
                return Err(SetupError::InvalidPacket {
                    reason: "truncated setup reason",
                });
            }
            let reason = String::from_utf8_lossy(&packet[8..end]).into_owned();
            if status == 0 {
                Err(SetupError::Rejected { reason })
            } else {
                Err(SetupError::AuthenticationRequired { reason })
            }
        }
        1 => parse_success(&packet[8..], major_le, minor),
        _ => Err(SetupError::InvalidPacket {
            reason: "unknown setup status",
        }),
    }
}

fn parse_success(data: &[u8], major: u16, minor: u16) -> Result<SetupInfo, SetupError> {
    let mut r = SetupReader::new(data);
    let release_number = r.u32()?;
    let resource_id_base = r.u32()?;
    let resource_id_mask = r.u32()?;
    let motion_buffer_size = r.u32()?;
    let vendor_length = usize::from(r.u16()?);
    let maximum_request_length = r.u16()?;
    if maximum_request_length == 0 {
        return Err(SetupError::InvalidPacket {
            reason: "zero maximum request length",
        });
    }
    let number_screens = usize::from(r.u8()?);
    let number_formats = usize::from(r.u8()?);
    if number_screens == 0 {
        return Err(SetupError::InvalidPacket {
            reason: "setup contains no screens",
        });
    }
    let image_byte_order = match r.u8()? {
        0 => ImageByteOrder::LsbFirst,
        1 => ImageByteOrder::MsbFirst,
        _ => {
            return Err(SetupError::InvalidPacket {
                reason: "invalid image byte order",
            })
        }
    };
    let bitmap_bit_order = match r.u8()? {
        0 => BitmapBitOrder::LeastSignificant,
        1 => BitmapBitOrder::MostSignificant,
        _ => {
            return Err(SetupError::InvalidPacket {
                reason: "invalid bitmap bit order",
            })
        }
    };
    let scanline_unit = r.u8()?;
    let scanline_pad = r.u8()?;
    let min_keycode = r.u8()?;
    let max_keycode = r.u8()?;
    if max_keycode < min_keycode {
        return Err(SetupError::InvalidPacket {
            reason: "invalid keycode range",
        });
    }
    r.skip(4)?; // pad

    let vendor_bytes = r.take(vendor_length)?;
    let vendor_pad = (4 - (vendor_length % 4)) % 4;
    r.skip(vendor_pad)?;
    let vendor = String::from_utf8_lossy(vendor_bytes).into_owned();

    let mut formats = Vec::with_capacity(number_formats);
    for _ in 0..number_formats {
        let depth = r.u8()?;
        let bits_per_pixel = r.u8()?;
        let scanline_pad = r.u8()?;
        r.skip(1 + 4)?;
        if !matches!(scanline_pad, 8 | 16 | 32) {
            return Err(SetupError::InvalidPacket {
                reason: "invalid pixmap scanline pad",
            });
        }
        formats.push(PixmapFormat {
            depth,
            bits_per_pixel,
            scanline_pad,
        });
    }

    let mut screens = Vec::with_capacity(number_screens);
    for _ in 0..number_screens {
        let root = r.u32()?;
        let colormap = r.u32()?;
        let white_pixel = r.u32()?;
        let black_pixel = r.u32()?;
        let input_mask = r.u32()?;
        let width_pixels = r.u16()?;
        let height_pixels = r.u16()?;
        let width_mm = r.u16()?;
        let height_mm = r.u16()?;
        let min_installed_maps = r.u16()?;
        let max_installed_maps = r.u16()?;
        let root_visual = r.u32()?;
        let backing_stores = r.u8()?;
        let save_under = match r.u8()? {
            0 => false,
            1 => true,
            _ => {
                return Err(SetupError::InvalidPacket {
                    reason: "invalid save-under flag",
                })
            }
        };
        if backing_stores > 2 {
            return Err(SetupError::InvalidPacket {
                reason: "invalid backing-store value",
            });
        }
        let root_depth = r.u8()?;
        let allowed_depth_count = usize::from(r.u8()?);

        let mut allowed_depths = Vec::with_capacity(allowed_depth_count);
        for _ in 0..allowed_depth_count {
            let depth = r.u8()?;
            r.skip(1)?;
            let visual_count = usize::from(r.u16()?);
            r.skip(4)?;
            let mut visuals = Vec::with_capacity(visual_count);
            for _ in 0..visual_count {
                let visual_id = r.u32()?;
                let class = r.u8()?;
                if class > 5 {
                    return Err(SetupError::InvalidPacket {
                        reason: "invalid visual class",
                    });
                }
                let bits_per_rgb_value = r.u8()?;
                let colormap_entries = r.u16()?;
                let red_mask = r.u32()?;
                let green_mask = r.u32()?;
                let blue_mask = r.u32()?;
                r.skip(4)?;
                visuals.push(VisualInfo {
                    visual_id,
                    class,
                    bits_per_rgb_value,
                    colormap_entries,
                    red_mask,
                    green_mask,
                    blue_mask,
                });
            }
            allowed_depths.push(DepthInfo { depth, visuals });
        }

        screens.push(ScreenInfo {
            root,
            colormap,
            white_pixel,
            black_pixel,
            input_mask,
            width_pixels,
            height_pixels,
            width_mm,
            height_mm,
            min_installed_maps,
            max_installed_maps,
            root_visual,
            backing_stores,
            save_under,
            root_depth,
            allowed_depths,
        });
    }

    if r.remaining() != 0 {
        return Err(SetupError::InvalidPacket {
            reason: "trailing setup data",
        });
    }

    Ok(SetupInfo {
        protocol_major_version: major,
        protocol_minor_version: minor,
        release_number,
        resource_id_base,
        resource_id_mask,
        motion_buffer_size,
        vendor,
        maximum_request_length,
        screens,
        formats,
        image_byte_order,
        bitmap_bit_order,
        scanline_unit,
        scanline_pad,
        min_keycode,
        max_keycode,
    })
}
