//! What GDI cannot draw well, with GDI+ (part of Windows): smooth corners, see-through layers, gradients and the art of
//! the player's own copy of the title (read from it at run time; nothing of the title is in the launcher). Text stays
//! with GDI, for ClearType.

use std::path::Path;

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Graphics::GdiPlus::*;

/// 32 bits a pixel, its colors already multiplied by its opacity.
const PARGB: i32 = 0x000E_200B;

/// GDI+ for the whole run (it ends with the program).
pub fn start() {
    let input = GdiplusStartupInput { GdiplusVersion: 1, DebugEventCallback: 0, SuppressBackgroundThread: 0, SuppressExternalCodecs: 0 };
    let mut token = 0usize;
    // SAFETY: the structure lives through the call; with GDI+'s own background thread no output is asked for.
    unsafe { GdiplusStartup(&mut token, &input, std::ptr::null_mut()) };
}

/// A color with its opacity, from GDI's (0x00BBGGRR).
pub const fn argb(c: COLORREF, a: u8) -> u32 {
    (a as u32) << 24 | (c & 0xff) << 16 | (c & 0xff00) | (c >> 16 & 0xff)
}

/// GDI+ drawing on a device context; every size here is in pixels.
pub struct Canvas(*mut GpGraphics);

impl Canvas {
    pub fn on(dc: HDC) -> Canvas {
        let mut g = std::ptr::null_mut();
        // SAFETY: the context outlives the canvas (both live through one paint).
        unsafe {
            GdipCreateFromHDC(dc, &mut g);
            if !g.is_null() {
                GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
                GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
                GdipSetInterpolationMode(g, InterpolationModeHighQualityBicubic);
                GdipSetCompositingQuality(g, CompositingQualityHighQuality);
            }
        }
        Canvas(g)
    }
    fn image_canvas(image: &Image) -> Canvas {
        let mut g = std::ptr::null_mut();
        // SAFETY: the image outlives the canvas.
        unsafe {
            GdipGetImageGraphicsContext(image.0.cast(), &mut g);
            if !g.is_null() {
                GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
                GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
                GdipSetInterpolationMode(g, InterpolationModeHighQualityBilinear);
            }
        }
        Canvas(g)
    }
    /// Only what is inside the rectangle is drawn, or everything again.
    pub fn clip(&self, rect: Option<(f32, f32, f32, f32)>) {
        if self.0.is_null() {
            return;
        }
        // SAFETY: a live canvas.
        unsafe {
            match rect {
                Some((x, y, w, h)) => GdipSetClipRect(self.0, x, y, w, h, CombineModeReplace),
                None => GdipResetClip(self.0),
            };
        }
    }
    /// What GDI draws next goes over what was drawn here.
    pub fn flush(&self) {
        if !self.0.is_null() {
            // SAFETY: a live canvas.
            unsafe { GdipFlush(self.0, FlushIntentionSync) };
        }
    }
    /// A rectangle with round corners as a path (to be freed).
    fn path(x: f32, y: f32, w: f32, h: f32, r: f32) -> *mut GpPath {
        let mut path = std::ptr::null_mut();
        let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
        // SAFETY: the path is made here and handed on.
        unsafe {
            GdipCreatePath(FillModeAlternate, &mut path);
            if path.is_null() {
                return path;
            }
            if r < 0.5 {
                GdipAddPathRectangle(path, x, y, w, h);
            } else {
                let d = r * 2.0;
                GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
                GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
                GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
                GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
                GdipClosePathFigure(path);
            }
        }
        path
    }
    pub fn round(&self, (x, y, w, h): (f32, f32, f32, f32), r: f32, color: u32) {
        if self.0.is_null() || w <= 0.0 || h <= 0.0 {
            return;
        }
        // SAFETY: path and brush are made and freed here.
        unsafe {
            let path = Self::path(x, y, w, h, r);
            let mut brush = std::ptr::null_mut();
            GdipCreateSolidFill(color, &mut brush);
            GdipFillPath(self.0, brush.cast(), path);
            GdipDeleteBrush(brush.cast());
            GdipDeletePath(path);
        }
    }
    pub fn round_line(&self, (x, y, w, h): (f32, f32, f32, f32), r: f32, color: u32, width: f32) {
        if self.0.is_null() || w <= 0.0 || h <= 0.0 {
            return;
        }
        // SAFETY: path and pen are made and freed here.
        unsafe {
            let path = Self::path(x, y, w, h, r);
            let mut pen = std::ptr::null_mut();
            GdipCreatePen1(color, width, UnitPixel, &mut pen);
            GdipDrawPath(self.0, pen, path);
            GdipDeletePen(pen);
            GdipDeletePath(path);
        }
    }
    pub fn ellipse(&self, (x, y, w, h): (f32, f32, f32, f32), color: u32) {
        if self.0.is_null() {
            return;
        }
        // SAFETY: the brush is made and freed here.
        unsafe {
            let mut brush = std::ptr::null_mut();
            GdipCreateSolidFill(color, &mut brush);
            GdipFillEllipse(self.0, brush.cast(), x, y, w, h);
            GdipDeleteBrush(brush.cast());
        }
    }
    pub fn ellipse_line(&self, (x, y, w, h): (f32, f32, f32, f32), color: u32, width: f32) {
        if self.0.is_null() {
            return;
        }
        // SAFETY: the pen is made and freed here.
        unsafe {
            let mut pen = std::ptr::null_mut();
            GdipCreatePen1(color, width, UnitPixel, &mut pen);
            GdipDrawEllipse(self.0, pen, x, y, w, h);
            GdipDeletePen(pen);
        }
    }
    /// Lines through the points, closed (`closed`, the last back to the first) or not.
    pub fn lines(&self, points: &[(f32, f32)], closed: bool, color: u32, width: f32) {
        if self.0.is_null() || points.len() < 2 {
            return;
        }
        let points: Vec<PointF> = points.iter().map(|&(x, y)| PointF { X: x, Y: y }).collect();
        // SAFETY: the pen is made and freed here; the points live through the call.
        unsafe {
            let mut pen = std::ptr::null_mut();
            GdipCreatePen1(color, width, UnitPixel, &mut pen);
            if closed {
                GdipDrawPolygon(self.0, pen, points.as_ptr(), points.len() as i32);
            } else {
                GdipDrawLines(self.0, pen, points.as_ptr(), points.len() as i32);
            }
            GdipDeletePen(pen);
        }
    }
    /// From one color to the other, down (`down`) or to the right.
    pub fn fade(&self, (x, y, w, h): (f32, f32, f32, f32), from: u32, to: u32, down: bool) {
        if self.0.is_null() || w <= 0.0 || h <= 0.0 {
            return;
        }
        let rect = RectF { X: x, Y: y, Width: w, Height: h };
        let mode = if down { LinearGradientModeVertical } else { LinearGradientModeHorizontal };
        // SAFETY: the brush is made and freed here.
        unsafe {
            let mut brush = std::ptr::null_mut();
            GdipCreateLineBrushFromRect(&rect, from, to, mode, WrapModeTileFlipXY, &mut brush);
            GdipFillRectangle(self.0, brush.cast(), x, y, w, h);
            GdipDeleteBrush(brush.cast());
        }
    }
    pub fn rect(&self, (x, y, w, h): (f32, f32, f32, f32), color: u32) {
        if self.0.is_null() || w <= 0.0 || h <= 0.0 {
            return;
        }
        // SAFETY: the brush is made and freed here.
        unsafe {
            let mut brush = std::ptr::null_mut();
            GdipCreateSolidFill(color, &mut brush);
            GdipFillRectangle(self.0, brush.cast(), x, y, w, h);
            GdipDeleteBrush(brush.cast());
        }
    }
    /// The picture stretched over the box; with `r`, its corners rounded.
    pub fn image(&self, image: &Image, (x, y, w, h): (f32, f32, f32, f32), r: f32) {
        if self.0.is_null() {
            return;
        }
        // SAFETY: the clip's path is made and freed here; the image lives on.
        unsafe {
            let path = if r > 0.0 { Self::path(x, y, w, h, r) } else { std::ptr::null_mut() };
            if !path.is_null() {
                GdipSetClipPath(self.0, path, CombineModeReplace);
            }
            GdipDrawImageRectRect(
                self.0,
                image.0.cast(),
                x,
                y,
                w,
                h,
                0.0,
                0.0,
                image.1 as f32,
                image.2 as f32,
                UnitPixel,
                std::ptr::null(),
                0,
                std::ptr::null_mut(),
            );
            if !path.is_null() {
                GdipResetClip(self.0);
                GdipDeletePath(path);
            }
        }
    }
    /// The picture inside the box as it is (`cover`: filling it, cut at the sides), its corners rounded, and of it
    /// only what is inside `within` (what the canvas is cut to, which is put back after).
    pub fn picture(&self, image: &Image, (x, y, w, h): (f32, f32, f32, f32), r: f32, cover: bool, within: Option<(f32, f32, f32, f32)>) {
        if self.0.is_null() || w <= 0.0 || h <= 0.0 {
            return;
        }
        let (sx, sy) = (w / image.1 as f32, h / image.2 as f32);
        let scale = if cover { sx.max(sy) } else { sx.min(sy) };
        let (iw, ih) = (image.1 as f32 * scale, image.2 as f32 * scale);
        let (ix, iy) = (x + (w - iw) / 2.0, y + (h - ih) / 2.0);
        let (px, py, pw, ph) = if cover { (x, y, w, h) } else { (ix, iy, iw, ih) };
        // SAFETY: the clip's path is made and freed here; the image lives on.
        unsafe {
            let path = Self::path(px, py, pw, ph, r);
            GdipSetClipPath(self.0, path, CombineModeReplace);
            if let Some((cx, cy, cw, ch)) = within {
                GdipSetClipRect(self.0, cx, cy, cw, ch, CombineModeIntersect);
            }
            let (from_w, from_h, none) = (image.1 as f32, image.2 as f32, std::ptr::null_mut());
            GdipDrawImageRectRect(self.0, image.0.cast(), ix, iy, iw, ih, 0.0, 0.0, from_w, from_h, UnitPixel, std::ptr::null(), 0, none);
            GdipDeletePath(path);
        }
        self.clip(within);
    }
    /// The picture covering the box (cut at the sides or at the top and bottom, never squeezed).
    pub fn cover(&self, image: &Image, (x, y, w, h): (f32, f32, f32, f32)) {
        let scale = (w / image.1 as f32).max(h / image.2 as f32);
        let (iw, ih) = (image.1 as f32 * scale, image.2 as f32 * scale);
        self.image(image, (x + (w - iw) / 2.0, y + (h - ih) / 2.0, iw, ih), 0.0);
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: made by GDI+, freed once.
            unsafe { GdipDeleteGraphics(self.0) };
        }
    }
}

/// A picture in memory: its bitmap, width and height.
pub struct Image(*mut GpBitmap, u32, u32);

// SAFETY: GDI+ lets any thread use a bitmap, one at a time: one made on another thread is handed over behind a lock.
unsafe impl Send for Image {}

impl Image {
    fn blank(w: u32, h: u32) -> Option<Image> {
        let mut bmp = std::ptr::null_mut();
        // SAFETY: GDI+ makes the memory (no scan line is given).
        let ok = unsafe { GdipCreateBitmapFromScan0(w as i32, h as i32, 0, PARGB, std::ptr::null(), &mut bmp) };
        (ok == Ok && !bmp.is_null()).then_some(Image(bmp, w, h))
    }
    /// A picture from a file, copied to memory: the file is let go at once.
    pub fn load(path: &Path) -> Option<Image> {
        Image::load_within(path, 8192, 8192)
    }
    /// The same, made smaller (never bigger) to be no more than `most_w` × `most_h`.
    pub fn load_within(path: &Path, most_w: u32, most_h: u32) -> Option<Image> {
        let name = crate::pc::wide_path(path);
        let mut file = std::ptr::null_mut();
        // SAFETY: the name ends in zero; the file's bitmap is freed before returning.
        unsafe {
            if GdipCreateBitmapFromFile(name.as_ptr(), &mut file) != Ok || file.is_null() {
                return None;
            }
            let (mut w, mut h) = (0u32, 0u32);
            GdipGetImageWidth(file.cast(), &mut w);
            GdipGetImageHeight(file.cast(), &mut h);
            let scale = (most_w as f32 / w.max(1) as f32).min(most_h as f32 / h.max(1) as f32).min(1.0);
            let (to_w, to_h) = (((w as f32 * scale) as u32).max(1), ((h as f32 * scale) as u32).max(1));
            let copy = if (1..=8192).contains(&w) && (1..=8192).contains(&h) { Image::blank(to_w, to_h) } else { None };
            if let Some(copy) = &copy {
                let g = Canvas::image_canvas(copy);
                if !g.0.is_null() {
                    GdipDrawImageRectRect(g.0, file.cast(), 0.0, 0.0, to_w as f32, to_h as f32, 0.0, 0.0, w as f32, h as f32, UnitPixel, std::ptr::null(), 0, std::ptr::null_mut());
                }
            }
            GdipDisposeImage(file.cast());
            copy
        }
    }
    pub fn size(&self) -> (u32, u32) {
        (self.1, self.2)
    }
    /// The picture softened, as if out of focus: shrunk a lot, then grown back in two steps.
    pub fn soft(&self) -> Option<Image> {
        let small = Image::blank((self.1 / 32).max(4), (self.2 / 32).max(4))?;
        Canvas::image_canvas(&small).image(self, (0.0, 0.0, small.1 as f32, small.2 as f32), 0.0);
        let middle = Image::blank((self.1 / 8).max(8), (self.2 / 8).max(8))?;
        Canvas::image_canvas(&middle).image(&small, (0.0, 0.0, middle.1 as f32, middle.2 as f32), 0.0);
        Some(middle)
    }
}

impl Drop for Image {
    fn drop(&mut self) {
        // SAFETY: made by GDI+, freed once.
        unsafe { GdipDisposeImage(self.0.cast()) };
    }
}

/// A bitmap of the screen's own kind, to draw into once and copy from many times.
pub struct Layer {
    pub map: HBITMAP,
    pub w: i32,
    pub h: i32,
}

impl Layer {
    pub fn new(like: HDC, w: i32, h: i32) -> Layer {
        // SAFETY: a plain bitmap, freed on drop.
        let map = unsafe { CreateCompatibleBitmap(like, w.max(1), h.max(1)) };
        Layer { map, w, h }
    }
    /// Draws into it with GDI (the context) and GDI+ (the canvas).
    pub fn draw(&self, like: HDC, f: impl FnOnce(HDC, &Canvas)) {
        // SAFETY: the context is made, used and freed here; the bitmap is put back.
        unsafe {
            let dc = CreateCompatibleDC(like);
            let old = SelectObject(dc, self.map);
            {
                let g = Canvas::on(dc);
                f(dc, &g);
            }
            SelectObject(dc, old);
            DeleteDC(dc);
        }
    }
    /// Copies it onto `to` at its top left.
    pub fn put(&self, to: HDC) {
        // SAFETY: the context is made, used and freed here.
        unsafe {
            let dc = CreateCompatibleDC(to);
            let old = SelectObject(dc, self.map);
            BitBlt(to, 0, 0, self.w, self.h, dc, 0, 0, SRCCOPY);
            SelectObject(dc, old);
            DeleteDC(dc);
        }
    }
}

impl Drop for Layer {
    fn drop(&mut self) {
        // SAFETY: made here, freed once (never selected into a context by then).
        unsafe { DeleteObject(self.map) };
    }
}
