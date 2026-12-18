//! High-level Stage 5 graphics client methods.

use crate::client::{check_sequence, Client, ClientError, Window};
use crate::connection::setup::{
    ImageByteOrder, PixmapFormat, ScreenInfo, VisualInfo,
};
use crate::graphics::{
    Arc, CoordMode, Drawable, Font, GcMask, GcValues, GetImageResult, GraphicsContext,
    GraphicsError, Image, ImageFormat, Pixmap, Point, PolyShape, Rectangle, Segment,
    ShapeExtentsReply, ShapeKind, ShapeOp, ShapeOrdering, ShapeRectanglesReply, ShapeVersion,
};
use crate::protocol::reply::{
    decode_alloc_color_reply, decode_alloc_named_color_reply, decode_get_image_reply,
    decode_lookup_color_reply, decode_query_colors_reply, decode_query_font_reply,
    decode_shape_get_rectangles_reply, decode_shape_input_selected_reply,
    decode_shape_query_extents_reply, decode_shape_query_version_reply,
    AllocColorReply, AllocNamedColorReply, LookupColorReply, QueryColorsReply, QueryFontReply,
    ShapeInputSelectedReply,
};
use crate::protocol::request;
use crate::resource::ResourceKind;

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct ShapeState {
    opcode: Option<u8>,
    version: Option<ShapeVersion>,
    unavailable: bool,
}

fn check_positive_dimension(field: &'static str, value: u16) -> Result<(), GraphicsError> {
    if value == 0 {
        return Err(GraphicsError::InvalidDimensions {
            field,
            value: 0,
        });
    }
    Ok(())
}

fn scanline_pad(pad: u8) -> Result<u64, GraphicsError> {
    match pad {
        8 | 16 | 32 => Ok(u64::from(pad)),
        _ => Err(GraphicsError::InvalidValue {
            field: "scanline_pad",
            value: u64::from(pad),
        }),
    }
}

fn round_up_bits(bits: u64, pad: u64) -> Result<u64, GraphicsError> {
    let remainder = bits % pad;
    if remainder == 0 {
        Ok(bits)
    } else {
        bits.checked_add(pad - remainder)
            .ok_or(GraphicsError::ImageLengthOverflow)
    }
}

fn xy_image_len(
    width: u16,
    height: u16,
    left_pad: u8,
    pad: u8,
    planes: u8,
) -> Result<usize, GraphicsError> {
    let pad_bits = scanline_pad(pad)?;
    if u64::from(left_pad) >= pad_bits {
        return Err(GraphicsError::InvalidValue {
            field: "left_pad",
            value: u64::from(left_pad),
        });
    }
    let row_bits = round_up_bits(u64::from(left_pad) + u64::from(width), pad_bits)?;
    let row_bytes = row_bits / 8;
    let total = row_bytes
        .checked_mul(u64::from(height))
        .and_then(|bytes| bytes.checked_mul(u64::from(planes)))
        .ok_or(GraphicsError::ImageLengthOverflow)?;
    usize::try_from(total).map_err(|_| GraphicsError::ImageLengthOverflow)
}

fn z_image_len(width: u16, height: u16, format: &PixmapFormat) -> Result<usize, GraphicsError> {
    if format.bits_per_pixel == 0 {
        return Err(GraphicsError::InvalidValue {
            field: "bits_per_pixel",
            value: 0,
        });
    }
    let pad_bits = scanline_pad(format.scanline_pad)?;
    let row_bits = u64::from(width) * u64::from(format.bits_per_pixel);
    let row_bits = round_up_bits(row_bits, pad_bits)?;
    let row_bytes = row_bits / 8;
    let total = row_bytes
        .checked_mul(u64::from(height))
        .ok_or(GraphicsError::ImageLengthOverflow)?;
    usize::try_from(total).map_err(|_| GraphicsError::ImageLengthOverflow)
}

impl Client {
    // ---- Visuals and setup formats -------------------------------------

    pub fn screen_info(&self) -> &ScreenInfo {
        &self.setup().screens[self.screen]
    }

    pub fn default_colormap(&self) -> u32 {
        self.screen_info().colormap
    }

    pub fn root_visual(&self) -> u32 {
        self.screen_info().root_visual
    }

    pub fn pixmap_format(&self, depth: u8) -> Option<&PixmapFormat> {
        self.setup().formats.iter().find(|format| format.depth == depth)
    }

    pub fn visuals(&self, depth: u8) -> Option<&[VisualInfo]> {
        self.screen_info()
            .allowed_depths
            .iter()
            .find(|info| info.depth == depth)
            .map(|info| info.visuals.as_slice())
    }

    pub fn find_visual(&self, visual_id: u32) -> Option<&VisualInfo> {
        self.screen_info()
            .allowed_depths
            .iter()
            .flat_map(|depth| depth.visuals.iter())
            .find(|visual| visual.visual_id == visual_id)
    }

    fn depth_advertised(&self, depth: u8) -> bool {
        self.screen_info().root_depth == depth
            || self.screen_info().allowed_depths.iter().any(|info| info.depth == depth)
            || self.setup().formats.iter().any(|format| format.depth == depth)
    }

    fn format_for_depth(&self, depth: u8) -> Result<PixmapFormat, GraphicsError> {
        self.pixmap_format(depth)
            .copied()
            .ok_or(GraphicsError::UnsupportedFormat { depth })
    }

    fn validate_gc(&self, gc: GraphicsContext) -> Result<u32, ClientError> {
        self.resources
            .validate(gc.handle(), ResourceKind::GraphicsContext)?;
        Ok(gc.raw())
    }

    fn validate_pixmap(&self, pixmap: Pixmap) -> Result<u32, ClientError> {
        self.resources.validate(pixmap.handle(), ResourceKind::Pixmap)?;
        Ok(pixmap.raw())
    }

    fn validate_font(&self, font: Font) -> Result<u32, ClientError> {
        self.resources.validate(font.handle(), ResourceKind::Font)?;
        Ok(font.raw())
    }

    fn drawable_info(&self, drawable: Drawable) -> Result<(u32, Option<u8>), ClientError> {
        match drawable {
            Drawable::Window(window) => {
                let raw = self.validate_window(window)?;
                let depth = self
                    .window_depths
                    .get(&raw)
                    .copied()
                    .or_else(|| (raw == self.root).then(|| self.screen_info().root_depth));
                Ok((raw, depth))
            }
            Drawable::Pixmap(pixmap) => {
                let raw = self.validate_pixmap(pixmap)?;
                Ok((raw, Some(pixmap.depth())))
            }
            Drawable::Root => Ok((self.root, Some(self.screen_info().root_depth))),
        }
    }

    // ---- Graphics contexts ---------------------------------------------

    pub fn create_gc(
        &mut self,
        drawable: Drawable,
        values: &GcValues,
    ) -> Result<GraphicsContext, ClientError> {
        let (drawable_raw, _) = self.drawable_info(drawable)?;
        let (mask, encoded) = values.encode();
        let handle = self.resources.allocate(ResourceKind::GraphicsContext)?;
        let raw = handle.raw();
        let result = self.request_no_reply(|buf, big| {
            request::create_gc(buf, raw, drawable_raw, mask.bits(), &encoded, big)
        });
        match result {
            Ok(_) => Ok(GraphicsContext::new(handle)),
            Err(ClientError::Encode(err)) => {
                let _ = self.resources.release(handle);
                Err(ClientError::Encode(err))
            }
            Err(err) => Err(err),
        }
    }

    pub fn change_gc(
        &mut self,
        gc: GraphicsContext,
        values: &GcValues,
    ) -> Result<u16, ClientError> {
        let raw = self.validate_gc(gc)?;
        let (mask, encoded) = values.encode();
        self.request_no_reply(|buf, big| {
            request::change_gc(buf, raw, mask.bits(), &encoded, big)
        })
    }

    pub fn copy_gc(
        &mut self,
        src: GraphicsContext,
        dst: GraphicsContext,
        components: GcMask,
    ) -> Result<u16, ClientError> {
        let src_raw = self.validate_gc(src)?;
        let dst_raw = self.validate_gc(dst)?;
        self.request_no_reply(|buf, big| {
            request::copy_gc(buf, src_raw, dst_raw, components.bits(), big)
        })
    }

    pub fn free_gc(&mut self, gc: GraphicsContext) -> Result<u16, ClientError> {
        let raw = self.validate_gc(gc)?;
        let sequence = self.request_no_reply(|buf, big| request::free_gc(buf, raw, big))?;
        self.resources.release(gc.handle())?;
        Ok(sequence)
    }

    // ---- Pixmaps --------------------------------------------------------

    pub fn create_pixmap(
        &mut self,
        drawable: Drawable,
        depth: u8,
        width: u16,
        height: u16,
    ) -> Result<Pixmap, ClientError> {
        let (drawable_raw, _) = self.drawable_info(drawable)?;
        if depth == 0 {
            return Err(GraphicsError::InvalidValue {
                field: "depth",
                value: 0,
            }
            .into());
        }
        if !self.depth_advertised(depth) {
            return Err(GraphicsError::UnsupportedDepth { depth }.into());
        }
        check_positive_dimension("width", width)?;
        check_positive_dimension("height", height)?;
        let handle = self.resources.allocate(ResourceKind::Pixmap)?;
        let raw = handle.raw();
        let result = self.request_no_reply(|buf, big| {
            request::create_pixmap(buf, raw, drawable_raw, depth, width, height, big)
        });
        match result {
            Ok(_) => Ok(Pixmap::new(handle, depth)),
            Err(ClientError::Encode(err)) => {
                let _ = self.resources.release(handle);
                Err(ClientError::Encode(err))
            }
            Err(err) => Err(err),
        }
    }

    pub fn free_pixmap(&mut self, pixmap: Pixmap) -> Result<u16, ClientError> {
        let raw = self.validate_pixmap(pixmap)?;
        let sequence =
            self.request_no_reply(|buf, big| request::free_pixmap(buf, raw, big))?;
        self.resources.release(pixmap.handle())?;
        Ok(sequence)
    }

    // ---- Images ---------------------------------------------------------

    pub fn put_image(
        &mut self,
        drawable: Drawable,
        gc: GraphicsContext,
        image: &Image,
        dst_x: i16,
        dst_y: i16,
    ) -> Result<u16, ClientError> {
        let (drawable_raw, drawable_depth) = self.drawable_info(drawable)?;
        let gc_raw = self.validate_gc(gc)?;
        if self.setup().image_byte_order != ImageByteOrder::LsbFirst {
            return Err(GraphicsError::UnsupportedImageByteOrder.into());
        }
        check_positive_dimension("width", image.width)?;
        check_positive_dimension("height", image.height)?;
        let expected = match image.format {
            ImageFormat::Bitmap => {
                if image.depth != 1 {
                    return Err(GraphicsError::InvalidValue {
                        field: "depth",
                        value: u64::from(image.depth),
                    }
                    .into());
                }
                if let Some(depth) = drawable_depth {
                    if depth != 1 {
                        return Err(GraphicsError::ImageDepthMismatch {
                            drawable: depth,
                            image: 1,
                        }
                        .into());
                    }
                }
                xy_image_len(
                    image.width,
                    image.height,
                    image.left_pad,
                    self.setup().scanline_pad,
                    1,
                )?
            }
            ImageFormat::XYPixmap => {
                if image.depth == 0 {
                    return Err(GraphicsError::InvalidValue {
                        field: "depth",
                        value: 0,
                    }
                    .into());
                }
                if let Some(depth) = drawable_depth {
                    if depth != image.depth {
                        return Err(GraphicsError::ImageDepthMismatch {
                            drawable: depth,
                            image: image.depth,
                        }
                        .into());
                    }
                } else if !self.depth_advertised(image.depth) {
                    return Err(GraphicsError::UnsupportedDepth { depth: image.depth }.into());
                }
                xy_image_len(
                    image.width,
                    image.height,
                    image.left_pad,
                    self.setup().scanline_pad,
                    image.depth,
                )?
            }
            ImageFormat::ZPixmap => {
                if image.left_pad != 0 {
                    return Err(GraphicsError::InvalidValue {
                        field: "left_pad",
                        value: u64::from(image.left_pad),
                    }
                    .into());
                }
                if image.depth == 0 {
                    return Err(GraphicsError::InvalidValue {
                        field: "depth",
                        value: 0,
                    }
                    .into());
                }
                if let Some(depth) = drawable_depth {
                    if depth != image.depth {
                        return Err(GraphicsError::ImageDepthMismatch {
                            drawable: depth,
                            image: image.depth,
                        }
                        .into());
                    }
                }
                let format = self.format_for_depth(image.depth)?;
                z_image_len(image.width, image.height, &format)?
            }
        };
        if image.data.len() != expected {
            return Err(GraphicsError::ImageLengthMismatch {
                expected,
                actual: image.data.len(),
            }
            .into());
        }
        self.request_no_reply(|buf, big| {
            request::put_image(
                buf,
                drawable_raw,
                gc_raw,
                image.format.raw(),
                image.depth,
                image.width,
                image.height,
                dst_x,
                dst_y,
                image.left_pad,
                &image.data,
                big,
            )
        })
    }

    pub fn get_image(
        &mut self,
        drawable: Drawable,
        format: ImageFormat,
        x: i16,
        y: i16,
        width: u16,
        height: u16,
        plane_mask: u32,
    ) -> Result<GetImageResult, ClientError> {
        if format == ImageFormat::Bitmap {
            return Err(GraphicsError::InvalidValue {
                field: "format",
                value: 0,
            }
            .into());
        }
        check_positive_dimension("width", width)?;
        check_positive_dimension("height", height)?;
        if self.setup().image_byte_order != ImageByteOrder::LsbFirst {
            return Err(GraphicsError::UnsupportedImageByteOrder.into());
        }
        let (drawable_raw, known_depth) = self.drawable_info(drawable)?;
        if format == ImageFormat::ZPixmap {
            if let Some(depth) = known_depth {
                let _ = self.format_for_depth(depth)?;
            }
        }
        let (sequence, reply) = self.request_reply(|buf, big| {
            request::get_image(
                buf,
                drawable_raw,
                format.raw(),
                x,
                y,
                width,
                height,
                plane_mask,
                big,
            )
        })?;
        let decoded = decode_get_image_reply(&reply)?;
        check_sequence(decoded.sequence, sequence)?;
        if let Some(depth) = known_depth {
            if decoded.depth != depth {
                return Err(GraphicsError::ImageDepthMismatch {
                    drawable: depth,
                    image: decoded.depth,
                }
                .into());
            }
        }
        let depth = decoded.depth;
        let expected = match format {
            ImageFormat::XYPixmap => {
                let depth_mask = if depth >= 32 {
                    u32::MAX
                } else {
                    (1u32 << depth) - 1
                };
                let planes = (plane_mask & depth_mask).count_ones() as u8;
                xy_image_len(width, height, 0, self.setup().scanline_pad, planes)?
            }
            ImageFormat::ZPixmap => {
                let format_info = self.format_for_depth(depth)?;
                z_image_len(width, height, &format_info)?
            }
            ImageFormat::Bitmap => return Err(GraphicsError::InvalidValue {
                field: "format",
                value: 0,
            }
            .into()),
        };
        if decoded.data.len() != expected {
            return Err(GraphicsError::ImageLengthMismatch {
                expected,
                actual: decoded.data.len(),
            }
            .into());
        }
        Ok(GetImageResult {
            sequence,
            visual: decoded.visual,
            image: Image::new(
                width,
                height,
                depth,
                format,
                0,
                decoded.data.to_vec(),
            ),
        })
    }

    // ---- Colors ---------------------------------------------------------

    fn validate_colormap(cmap: u32) -> Result<(), GraphicsError> {
        if cmap == 0 {
            return Err(GraphicsError::InvalidValue {
                field: "colormap",
                value: 0,
            });
        }
        Ok(())
    }

    pub fn alloc_color(
        &mut self,
        cmap: u32,
        red: u16,
        green: u16,
        blue: u16,
    ) -> Result<AllocColorReply, ClientError> {
        Self::validate_colormap(cmap)?;
        let (sequence, reply) = self.request_reply(|buf, big| {
            request::alloc_color(buf, cmap, red, green, blue, big)
        })?;
        let decoded = decode_alloc_color_reply(&reply)?;
        check_sequence(decoded.sequence, sequence)?;
        Ok(decoded)
    }

    pub fn alloc_named_color(
        &mut self,
        cmap: u32,
        name: &[u8],
    ) -> Result<AllocNamedColorReply, ClientError> {
        Self::validate_colormap(cmap)?;
        if name.is_empty() {
            return Err(GraphicsError::EmptyList { field: "name" }.into());
        }
        let (sequence, reply) =
            self.request_reply(|buf, big| request::alloc_named_color(buf, cmap, name, big))?;
        let decoded = decode_alloc_named_color_reply(&reply)?;
        check_sequence(decoded.sequence, sequence)?;
        Ok(decoded)
    }

    pub fn free_colors(
        &mut self,
        cmap: u32,
        plane_mask: u32,
        pixels: &[u32],
    ) -> Result<u16, ClientError> {
        Self::validate_colormap(cmap)?;
        if pixels.is_empty() {
            return Err(GraphicsError::EmptyList { field: "pixels" }.into());
        }
        self.request_no_reply(|buf, big| {
            request::free_colors(buf, cmap, plane_mask, pixels, big)
        })
    }

    pub fn query_colors(
        &mut self,
        cmap: u32,
        pixels: &[u32],
    ) -> Result<QueryColorsReply, ClientError> {
        Self::validate_colormap(cmap)?;
        if pixels.is_empty() {
            return Err(GraphicsError::EmptyList { field: "pixels" }.into());
        }
        let (sequence, reply) =
            self.request_reply(|buf, big| request::query_colors(buf, cmap, pixels, big))?;
        let decoded = decode_query_colors_reply(&reply)?;
        check_sequence(decoded.sequence, sequence)?;
        Ok(decoded)
    }

    pub fn lookup_color(
        &mut self,
        cmap: u32,
        name: &[u8],
    ) -> Result<LookupColorReply, ClientError> {
        Self::validate_colormap(cmap)?;
        if name.is_empty() {
            return Err(GraphicsError::EmptyList { field: "name" }.into());
        }
        let (sequence, reply) =
            self.request_reply(|buf, big| request::lookup_color(buf, cmap, name, big))?;
        let decoded = decode_lookup_color_reply(&reply)?;
        check_sequence(decoded.sequence, sequence)?;
        Ok(decoded)
    }

    // ---- Drawing --------------------------------------------------------

    pub fn clear_area(
        &mut self,
        window: Window,
        exposures: bool,
        x: i16,
        y: i16,
        width: u16,
        height: u16,
    ) -> Result<u16, ClientError> {
        let raw = self.validate_window(window)?;
        self.request_no_reply(|buf, big| {
            request::clear_area(buf, exposures, raw, x, y, width, height, big)
        })
    }

    pub fn copy_area(
        &mut self,
        src: Drawable,
        dst: Drawable,
        gc: GraphicsContext,
        src_x: i16,
        src_y: i16,
        dst_x: i16,
        dst_y: i16,
        width: u16,
        height: u16,
    ) -> Result<u16, ClientError> {
        let (src_raw, _) = self.drawable_info(src)?;
        let (dst_raw, _) = self.drawable_info(dst)?;
        let gc_raw = self.validate_gc(gc)?;
        self.request_no_reply(|buf, big| {
            request::copy_area(
                buf, src_raw, dst_raw, gc_raw, src_x, src_y, dst_x, dst_y, width, height, big,
            )
        })
    }

    pub fn copy_plane(
        &mut self,
        src: Drawable,
        dst: Drawable,
        gc: GraphicsContext,
        src_x: i16,
        src_y: i16,
        dst_x: i16,
        dst_y: i16,
        width: u16,
        height: u16,
        bit_plane: u32,
    ) -> Result<u16, ClientError> {
        let (src_raw, _) = self.drawable_info(src)?;
        let (dst_raw, _) = self.drawable_info(dst)?;
        let gc_raw = self.validate_gc(gc)?;
        self.request_no_reply(|buf, big| {
            request::copy_plane(
                buf, src_raw, dst_raw, gc_raw, src_x, src_y, dst_x, dst_y, width, height,
                bit_plane, big,
            )
        })
    }

    pub fn poly_point(
        &mut self,
        drawable: Drawable,
        gc: GraphicsContext,
        coord_mode: CoordMode,
        points: &[Point],
    ) -> Result<u16, ClientError> {
        let (drawable_raw, _) = self.drawable_info(drawable)?;
        let gc_raw = self.validate_gc(gc)?;
        self.request_no_reply(|buf, big| {
            request::poly_point(buf, drawable_raw, gc_raw, coord_mode.raw(), points, big)
        })
    }

    pub fn poly_line(
        &mut self,
        drawable: Drawable,
        gc: GraphicsContext,
        coord_mode: CoordMode,
        points: &[Point],
    ) -> Result<u16, ClientError> {
        let (drawable_raw, _) = self.drawable_info(drawable)?;
        let gc_raw = self.validate_gc(gc)?;
        self.request_no_reply(|buf, big| {
            request::poly_line(buf, drawable_raw, gc_raw, coord_mode.raw(), points, big)
        })
    }

    pub fn poly_segment(
        &mut self,
        drawable: Drawable,
        gc: GraphicsContext,
        segments: &[Segment],
    ) -> Result<u16, ClientError> {
        let (drawable_raw, _) = self.drawable_info(drawable)?;
        let gc_raw = self.validate_gc(gc)?;
        self.request_no_reply(|buf, big| {
            request::poly_segment(buf, drawable_raw, gc_raw, segments, big)
        })
    }

    pub fn poly_rectangle(
        &mut self,
        drawable: Drawable,
        gc: GraphicsContext,
        rectangles: &[Rectangle],
    ) -> Result<u16, ClientError> {
        let (drawable_raw, _) = self.drawable_info(drawable)?;
        let gc_raw = self.validate_gc(gc)?;
        self.request_no_reply(|buf, big| {
            request::poly_rectangle(buf, drawable_raw, gc_raw, rectangles, big)
        })
    }

    pub fn poly_arc(
        &mut self,
        drawable: Drawable,
        gc: GraphicsContext,
        arcs: &[Arc],
    ) -> Result<u16, ClientError> {
        let (drawable_raw, _) = self.drawable_info(drawable)?;
        let gc_raw = self.validate_gc(gc)?;
        self.request_no_reply(|buf, big| {
            request::poly_arc(buf, drawable_raw, gc_raw, arcs, big)
        })
    }

    pub fn fill_poly(
        &mut self,
        drawable: Drawable,
        gc: GraphicsContext,
        shape: PolyShape,
        coord_mode: CoordMode,
        points: &[Point],
    ) -> Result<u16, ClientError> {
        let (drawable_raw, _) = self.drawable_info(drawable)?;
        let gc_raw = self.validate_gc(gc)?;
        self.request_no_reply(|buf, big| {
            request::fill_poly(
                buf,
                drawable_raw,
                gc_raw,
                shape.raw(),
                coord_mode.raw(),
                points,
                big,
            )
        })
    }

    pub fn poly_fill_rectangle(
        &mut self,
        drawable: Drawable,
        gc: GraphicsContext,
        rectangles: &[Rectangle],
    ) -> Result<u16, ClientError> {
        let (drawable_raw, _) = self.drawable_info(drawable)?;
        let gc_raw = self.validate_gc(gc)?;
        self.request_no_reply(|buf, big| {
            request::poly_fill_rectangle(buf, drawable_raw, gc_raw, rectangles, big)
        })
    }

    pub fn poly_fill_arc(
        &mut self,
        drawable: Drawable,
        gc: GraphicsContext,
        arcs: &[Arc],
    ) -> Result<u16, ClientError> {
        let (drawable_raw, _) = self.drawable_info(drawable)?;
        let gc_raw = self.validate_gc(gc)?;
        self.request_no_reply(|buf, big| {
            request::poly_fill_arc(buf, drawable_raw, gc_raw, arcs, big)
        })
    }

    // ---- Core fonts and text -------------------------------------------

    pub fn open_font(&mut self, name: &[u8]) -> Result<Font, ClientError> {
        if name.is_empty() {
            return Err(GraphicsError::EmptyList { field: "name" }.into());
        }
        let handle = self.resources.allocate(ResourceKind::Font)?;
        let raw = handle.raw();
        let result = self.request_no_reply(|buf, big| request::open_font(buf, raw, name, big));
        match result {
            Ok(_) => Ok(Font::new(handle)),
            Err(ClientError::Encode(err)) => {
                let _ = self.resources.release(handle);
                Err(ClientError::Encode(err))
            }
            Err(err) => Err(err),
        }
    }

    pub fn close_font(&mut self, font: Font) -> Result<u16, ClientError> {
        let raw = self.validate_font(font)?;
        let sequence = self.request_no_reply(|buf, big| request::close_font(buf, raw, big))?;
        self.resources.release(font.handle())?;
        Ok(sequence)
    }

    pub fn query_font(&mut self, font: Font) -> Result<QueryFontReply, ClientError> {
        let raw = self.validate_font(font)?;
        let (sequence, reply) =
            self.request_reply(|buf, big| request::query_font(buf, raw, big))?;
        let decoded = decode_query_font_reply(&reply)?;
        check_sequence(decoded.sequence, sequence)?;
        Ok(decoded)
    }

    pub fn image_text8(
        &mut self,
        drawable: Drawable,
        gc: GraphicsContext,
        x: i16,
        y: i16,
        text: &[u8],
    ) -> Result<u16, ClientError> {
        if text.is_empty() {
            return Err(GraphicsError::EmptyList { field: "text" }.into());
        }
        if text.len() > 255 {
            return Err(GraphicsError::TooManyItems {
                field: "text",
                count: text.len(),
                max: 255,
            }
            .into());
        }
        let (drawable_raw, _) = self.drawable_info(drawable)?;
        let gc_raw = self.validate_gc(gc)?;
        self.request_no_reply(|buf, big| {
            request::image_text8(buf, drawable_raw, gc_raw, x, y, text, big)
        })
    }

    pub fn image_text16(
        &mut self,
        drawable: Drawable,
        gc: GraphicsContext,
        x: i16,
        y: i16,
        text: &[u16],
    ) -> Result<u16, ClientError> {
        if text.is_empty() {
            return Err(GraphicsError::EmptyList { field: "text" }.into());
        }
        if text.len() > 255 {
            return Err(GraphicsError::TooManyItems {
                field: "text",
                count: text.len(),
                max: 255,
            }
            .into());
        }
        let (drawable_raw, _) = self.drawable_info(drawable)?;
        let gc_raw = self.validate_gc(gc)?;
        self.request_no_reply(|buf, big| {
            request::image_text16(buf, drawable_raw, gc_raw, x, y, text, big)
        })
    }

    // ---- SHAPE extension ------------------------------------------------

    pub fn query_extension(
        &mut self,
        name: &[u8],
    ) -> Result<crate::protocol::reply::QueryExtensionReply, ClientError> {
        if let Some(cached) = self.extensions.get(name) {
            return Ok(cached);
        }
        let (sequence, reply) =
            self.request_reply(|buf, big| request::query_extension(buf, name, big))?;
        let decoded = crate::protocol::reply::decode_query_extension_reply(&reply)?;
        check_sequence(decoded.sequence, sequence)?;
        self.extensions.insert(name, decoded);
        Ok(decoded)
    }

    /// Minimal XKB discovery/negotiation.
    ///
    /// Returns `None` when the server has no XKEYBOARD extension,
    /// `Some(XkbSupport::Unsupported)` when the extension rejects the
    /// requested 1.0 protocol, and `Some(XkbSupport::Supported(version))` when
    /// negotiated.  XENUS does not configure XKB keymaps or consume XKB events.
    pub fn query_xkb_version(
        &mut self,
    ) -> Result<Option<crate::extensions::XkbSupport>, ClientError> {
        if let Some(cached) = self.extensions.xkb {
            return Ok(cached);
        }
        let ext = self.query_extension(b"XKEYBOARD")?;
        if !ext.present {
            self.extensions.xkb = Some(None);
            return Ok(None);
        }
        if ext.major_opcode < 128 {
            return Err(GraphicsError::InvalidExtensionOpcode {
                value: ext.major_opcode,
            }
            .into());
        }
        let opcode = ext.major_opcode;
        let (sequence, reply) = self.request_reply(|buf, big| {
            request::xkb_use_extension(buf, opcode, 1, 0, big)
        })?;
        let decoded = crate::protocol::reply::decode_xkb_use_extension_reply(&reply)?;
        check_sequence(decoded.sequence, sequence)?;
        let result = if decoded.supported {
            Some(crate::extensions::XkbSupport::Supported(
                crate::extensions::XkbVersion {
                    major: decoded.server_major,
                    minor: decoded.server_minor,
                },
            ))
        } else {
            Some(crate::extensions::XkbSupport::Unsupported)
        };
        self.extensions.xkb = Some(result);
        Ok(result)
    }

    pub fn query_shape_version(&mut self) -> Result<Option<ShapeVersion>, ClientError> {
        if self.shape.unavailable {
            return Ok(None);
        }
        if let Some(version) = self.shape.version {
            return Ok(Some(version));
        }
        let ext = self.query_extension(b"SHAPE")?;
        if !ext.present {
            self.shape.unavailable = true;
            return Ok(None);
        }
        if ext.major_opcode < 128 {
            return Err(GraphicsError::InvalidExtensionOpcode {
                value: ext.major_opcode,
            }
            .into());
        }
        let opcode = ext.major_opcode;
        self.shape.opcode = Some(opcode);
        let (sequence, reply) =
            self.request_reply(|buf, big| request::shape_query_version(buf, opcode, big))?;
        let decoded = decode_shape_query_version_reply(&reply)?;
        check_sequence(decoded.sequence, sequence)?;
        if decoded.version.major != 1 {
            return Err(GraphicsError::UnsupportedExtensionVersion {
                name: "SHAPE",
                major: decoded.version.major,
                minor: decoded.version.minor,
            }
            .into());
        }
        self.shape.version = Some(decoded.version);
        Ok(Some(decoded.version))
    }

    pub fn query_shape(&mut self) -> Result<Option<ShapeVersion>, ClientError> {
        self.query_shape_version()
    }

    fn ensure_shape_opcode(&mut self) -> Result<u8, ClientError> {
        match self.query_shape_version()? {
            Some(_) => self.shape.opcode.ok_or_else(|| {
                GraphicsError::InvalidExtensionOpcode { value: 0 }.into()
            }),
            None => Err(GraphicsError::ExtensionUnavailable { name: "SHAPE" }.into()),
        }
    }

    pub fn shape_rectangles(
        &mut self,
        dest: Window,
        dest_kind: ShapeKind,
        op: ShapeOp,
        ordering: ShapeOrdering,
        rectangles: &[Rectangle],
        x_off: i16,
        y_off: i16,
    ) -> Result<u16, ClientError> {
        let dest_raw = self.validate_window(dest)?;
        let opcode = self.ensure_shape_opcode()?;
        self.request_no_reply(|buf, big| {
            request::shape_rectangles(
                buf,
                opcode,
                op.raw(),
                dest_kind.raw(),
                ordering.raw(),
                dest_raw,
                x_off,
                y_off,
                rectangles,
                big,
            )
        })
    }

    pub fn shape_mask(
        &mut self,
        dest: Window,
        dest_kind: ShapeKind,
        op: ShapeOp,
        src: Pixmap,
        x_off: i16,
        y_off: i16,
    ) -> Result<u16, ClientError> {
        let dest_raw = self.validate_window(dest)?;
        let src_raw = self.validate_pixmap(src)?;
        let opcode = self.ensure_shape_opcode()?;
        self.request_no_reply(|buf, big| {
            request::shape_mask(
                buf,
                opcode,
                op.raw(),
                dest_kind.raw(),
                dest_raw,
                x_off,
                y_off,
                src_raw,
                big,
            )
        })
    }

    pub fn shape_combine(
        &mut self,
        dest: Window,
        dest_kind: ShapeKind,
        op: ShapeOp,
        src: Window,
        src_kind: ShapeKind,
        x_off: i16,
        y_off: i16,
    ) -> Result<u16, ClientError> {
        let dest_raw = self.validate_window(dest)?;
        let src_raw = self.validate_window(src)?;
        let opcode = self.ensure_shape_opcode()?;
        self.request_no_reply(|buf, big| {
            request::shape_combine(
                buf,
                opcode,
                op.raw(),
                dest_kind.raw(),
                src_kind.raw(),
                dest_raw,
                x_off,
                y_off,
                src_raw,
                big,
            )
        })
    }

    pub fn shape_offset(
        &mut self,
        dest: Window,
        dest_kind: ShapeKind,
        x_off: i16,
        y_off: i16,
    ) -> Result<u16, ClientError> {
        let dest_raw = self.validate_window(dest)?;
        let opcode = self.ensure_shape_opcode()?;
        self.request_no_reply(|buf, big| {
            request::shape_offset(buf, opcode, dest_kind.raw(), dest_raw, x_off, y_off, big)
        })
    }

    pub fn shape_query_extents(
        &mut self,
        window: Window,
    ) -> Result<ShapeExtentsReply, ClientError> {
        let window_raw = self.validate_window(window)?;
        let opcode = self.ensure_shape_opcode()?;
        let (sequence, reply) = self.request_reply(|buf, big| {
            request::shape_query_extents(buf, opcode, window_raw, big)
        })?;
        let decoded = decode_shape_query_extents_reply(&reply)?;
        check_sequence(decoded.sequence, sequence)?;
        Ok(decoded)
    }

    pub fn shape_select_input(
        &mut self,
        window: Window,
        enable: bool,
    ) -> Result<u16, ClientError> {
        let window_raw = self.validate_window(window)?;
        let opcode = self.ensure_shape_opcode()?;
        self.request_no_reply(|buf, big| {
            request::shape_select_input(buf, opcode, window_raw, enable, big)
        })
    }

    pub fn shape_input_selected(
        &mut self,
        window: Window,
    ) -> Result<ShapeInputSelectedReply, ClientError> {
        let window_raw = self.validate_window(window)?;
        let opcode = self.ensure_shape_opcode()?;
        let (sequence, reply) = self.request_reply(|buf, big| {
            request::shape_input_selected(buf, opcode, window_raw, big)
        })?;
        let decoded = decode_shape_input_selected_reply(&reply)?;
        check_sequence(decoded.sequence, sequence)?;
        Ok(decoded)
    }

    pub fn shape_get_rectangles(
        &mut self,
        window: Window,
        kind: ShapeKind,
    ) -> Result<ShapeRectanglesReply, ClientError> {
        let window_raw = self.validate_window(window)?;
        let opcode = self.ensure_shape_opcode()?;
        let (sequence, reply) = self.request_reply(|buf, big| {
            request::shape_get_rectangles(buf, opcode, window_raw, kind.raw(), big)
        })?;
        let decoded = decode_shape_get_rectangles_reply(&reply)?;
        check_sequence(decoded.sequence, sequence)?;
        Ok(decoded)
    }
}

/// XKB repeat-delay settings in milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct XkbRepeatSettings {
    pub delay_ms: u16,
    pub interval_ms: u16,
}

impl Client {
    fn xkb_opcode(&mut self) -> Result<Option<u8>, ClientError> {
        let ext = self.query_extension(b"XKEYBOARD")?;
        if !ext.present || ext.major_opcode < 128 {
            return Ok(None);
        }
        Ok(Some(ext.major_opcode))
    }

    pub fn xkb_get_repeat(&mut self) -> Result<Option<XkbRepeatSettings>, ClientError> {
        let Some(opcode) = self.xkb_opcode()? else { return Ok(None); };
        let (sequence, reply) = self.request_reply(|buf, big| {
            request::xkb_get_controls(buf, opcode, 0x0100, big)
        })?;
        if reply.len() < 92 {
            return Err(GraphicsError::InvalidValue { field: "XKB GetControls reply length", value: reply.len() as u64 }.into());
        }
        let seq = u16::from_le_bytes([reply[2], reply[3]]);
        check_sequence(sequence, seq)?;
        Ok(Some(XkbRepeatSettings {
            delay_ms: u16::from_le_bytes([reply[20], reply[21]]),
            interval_ms: u16::from_le_bytes([reply[22], reply[23]]),
        }))
    }

    pub fn xkb_set_repeat(&mut self, delay_ms: u16, interval_ms: u16) -> Result<bool, ClientError> {
        let Some(opcode) = self.xkb_opcode()? else { return Ok(false); };
        self.request_no_reply(|buf, big| {
            request::xkb_set_repeat(buf, opcode, 0x0100, delay_ms, interval_ms, big)
        })?;
        Ok(true)
    }

    pub fn xkb_get_symbols_name(&mut self) -> Result<Option<u32>, ClientError> {
        let Some(opcode) = self.xkb_opcode()? else { return Ok(None); };
        let (sequence, reply) = self.request_reply(|buf, big| {
            request::xkb_get_names(buf, opcode, 0x0100, 1 << 2, big)
        })?;
        if reply.len() < 36 {
            return Err(GraphicsError::InvalidValue { field: "XKB GetNames reply length", value: reply.len() as u64 }.into());
        }
        let seq = u16::from_le_bytes([reply[2], reply[3]]);
        check_sequence(sequence, seq)?;
        Ok(Some(u32::from_le_bytes([reply[32], reply[33], reply[34], reply[35]])))
    }
}
