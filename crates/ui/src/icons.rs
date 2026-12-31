//! Non-blocking Windows executable icon extraction into cached `rune::Pixels`.
//!
//! `SHGetFileInfoW` and `GetDIBits` run exclusively on a dedicated background
//! worker thread so disk/Shell I/O never stalls the UI frame loop.

use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::sync::mpsc::{self, Receiver, Sender};

use protocol::AppKey;
use rune::Pixels;
use tiny_skia::{
    Color, FillRule, Paint, PathBuilder, Pixmap, Stroke, Transform,
};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDIBits, GetObjectW, HBITMAP,
};
use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;
use windows::Win32::UI::Shell::{
    SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGetFileInfoW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyIcon, GetIconInfo, HICON, ICONINFO,
};
use windows::core::PCWSTR;

struct ExtractedRgba {
    key: String,
    rgba: Option<(u32, u32, Vec<u8>)>,
}

/// Caches extracted Windows executable icons as GPU-uploadable [`rune::Pixels`].
pub struct IconCache {
    cache: HashMap<String, Option<Pixels>>,
    requested: HashSet<String>,
    req_tx: Option<Sender<(String, String)>>,
    ready_rx: Option<Receiver<ExtractedRgba>>,
    fallback_app: Pixels,
    fallback_system: Pixels,
    fallback_unknown: Pixels,
}

impl Default for IconCache {
    fn default() -> Self {
        Self::new()
    }
}

impl IconCache {
    /// Creates an [`IconCache`] with pre-rendered neutral Signal Scope fallback
    /// badges. Background extraction is started lazily via [`Self::start_worker`].
    pub fn new() -> Self {
        Self {
            cache: HashMap::new(),
            requested: HashSet::new(),
            req_tx: None,
            ready_rx: None,
            fallback_app: render_fallback_badge(
                Color::from_rgba8(52, 56, 66, 255),
                true,
            ),
            fallback_system: render_fallback_badge(
                Color::from_rgba8(74, 144, 217, 255),
                false,
            ),
            fallback_unknown: render_fallback_badge(
                Color::from_rgba8(78, 82, 92, 220),
                false,
            ),
        }
    }

    /// Spawns the background icon extraction thread and invokes `on_ready`
    /// whenever one or more extracted icons are ready to upload.
    pub fn start_worker(&mut self, on_ready: impl Fn() + Send + 'static) {
        if self.req_tx.is_some() {
            return;
        }
        let (req_tx, req_rx) = mpsc::channel::<(String, String)>();
        let (ready_tx, ready_rx) = mpsc::channel::<ExtractedRgba>();
        let _ = std::thread::Builder::new()
            .name("sluice-icon-worker".to_string())
            .spawn(move || {
                while let Ok((key, path)) = req_rx.recv() {
                    let rgba = extract_exe_rgba(&path);
                    if ready_tx.send(ExtractedRgba { key, rgba }).is_err() {
                        break;
                    }
                    on_ready();
                }
            });
        self.req_tx = Some(req_tx);
        self.ready_rx = Some(ready_rx);
    }

    /// Enqueues an executable path for asynchronous icon extraction without
    /// blocking the UI thread.
    pub fn prefetch(&mut self, exe_path: Option<&str>) {
        let Some(path) = exe_path else { return };
        let key = path.to_lowercase();
        if !self.requested.insert(key.clone()) {
            return;
        }
        if let Some(tx) = &self.req_tx {
            let _ = tx.send((key, path.to_string()));
        }
    }

    /// Uploads any icons finished by the background worker into `Pixels`.
    /// Returns `true` if at least one icon was added.
    pub fn drain_ready(&mut self) -> bool {
        let Some(rx) = &self.ready_rx else {
            return false;
        };
        let mut changed = false;
        while let Ok(item) = rx.try_recv() {
            let slot = item.rgba.map(|(w, h, rgba)| {
                let px = Pixels::new();
                px.set(w, h, rgba);
                px
            });
            self.cache.insert(item.key, slot);
            changed = true;
        }
        changed
    }

    /// Returns a cached [`Pixels`] handle for `app_key` / `exe_path` without
    /// performing file I/O during rendering.
    pub fn get(&self, app_key: &str, exe_path: Option<&str>) -> &Pixels {
        if let Some(path) = exe_path {
            let key = path.to_lowercase();
            if let Some(Some(px)) = self.cache.get(&key) {
                return px;
            }
        }
        if app_key == AppKey::SYSTEM {
            &self.fallback_system
        } else if app_key == AppKey::UNKNOWN {
            &self.fallback_unknown
        } else {
            &self.fallback_app
        }
    }
}

fn extract_exe_rgba(exe_path: &str) -> Option<(u32, u32, Vec<u8>)> {
    let wide: Vec<u16> =
        exe_path.encode_utf16().chain(std::iter::once(0)).collect();
    let mut info = SHFILEINFOW::default();
    let res = unsafe {
        SHGetFileInfoW(
            PCWSTR(wide.as_ptr()),
            FILE_FLAGS_AND_ATTRIBUTES(0),
            Some(&mut info),
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        )
    };
    if res == 0 || info.hIcon.is_invalid() {
        return None;
    }
    let px = hicon_to_rgba(info.hIcon);
    let _ = unsafe { DestroyIcon(info.hIcon) };
    px
}

fn hicon_to_rgba(hicon: HICON) -> Option<(u32, u32, Vec<u8>)> {
    let mut icon_info = ICONINFO::default();
    unsafe { GetIconInfo(hicon, &mut icon_info).ok()? };

    let result = if !icon_info.hbmColor.is_invalid() {
        extract_color_bitmap(icon_info.hbmColor, icon_info.hbmMask)
    } else {
        None
    };

    if !icon_info.hbmColor.is_invalid() {
        let _ = unsafe { DeleteObject(icon_info.hbmColor.into()) };
    }
    if !icon_info.hbmMask.is_invalid() {
        let _ = unsafe { DeleteObject(icon_info.hbmMask.into()) };
    }
    result
}

fn extract_color_bitmap(
    hbm_color: HBITMAP,
    hbm_mask: HBITMAP,
) -> Option<(u32, u32, Vec<u8>)> {
    let mut bmp: BITMAP = unsafe { zeroed() };
    let got = unsafe {
        GetObjectW(
            hbm_color.into(),
            size_of::<BITMAP>() as i32,
            Some((&mut bmp as *mut BITMAP).cast::<c_void>()),
        )
    };
    if got == 0 || bmp.bmWidth <= 0 || bmp.bmHeight <= 0 {
        return None;
    }

    let width = bmp.bmWidth as u32;
    let height = bmp.bmHeight as u32;
    let mut rgba = read_bgra_pixels(hbm_color, width, height)?;

    let has_alpha = rgba.as_chunks::<4>().0.iter().any(|px| px[3] != 0);
    if !has_alpha {
        apply_mask_alpha(&mut rgba, hbm_mask, width, height);
    }

    for px in rgba.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
    }

    Some((width, height, rgba))
}

fn read_bgra_pixels(hbm: HBITMAP, width: u32, height: u32) -> Option<Vec<u8>> {
    let dc = unsafe { CreateCompatibleDC(None) };
    if dc.is_invalid() {
        return None;
    }
    let mut bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width as i32,
            biHeight: -(height as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut buf = vec![0u8; (width * height * 4) as usize];
    let lines = unsafe {
        GetDIBits(
            dc,
            hbm,
            0,
            height,
            Some(buf.as_mut_ptr().cast::<c_void>()),
            &mut bmi,
            DIB_RGB_COLORS,
        )
    };
    let _ = unsafe { DeleteDC(dc) };
    (lines > 0).then_some(buf)
}

fn apply_mask_alpha(
    pixels: &mut [u8],
    hbm_mask: HBITMAP,
    width: u32,
    height: u32,
) {
    if !hbm_mask.is_invalid()
        && let Some(mask) = read_bgra_pixels(hbm_mask, width, height)
    {
        for (px, m) in pixels
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(mask.as_chunks::<4>().0.iter())
        {
            px[3] = if m[0] == 0 { 255 } else { 0 };
        }
        return;
    }
    for px in pixels.as_chunks_mut::<4>().0 {
        px[3] = 255;
    }
}

fn render_fallback_badge(accent: Color, is_window: bool) -> Pixels {
    let size = 32u32;
    let mut pixmap = Pixmap::new(size, size).expect("valid 32x32 pixmap");

    let mut bg = Paint::default();
    bg.set_color(accent);
    bg.anti_alias = true;
    if let Some(rect) = rounded_rect_path(2.0, 2.0, 28.0, 28.0, 5.0) {
        pixmap.fill_path(
            &rect,
            &bg,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }

    let mut fg = Paint::default();
    fg.set_color(Color::from_rgba8(244, 244, 245, 235));
    fg.anti_alias = true;
    let stroke = Stroke {
        width: 2.0,
        ..Default::default()
    };
    if is_window {
        if let Some(frame) = rounded_rect_path(8.0, 9.0, 16.0, 14.0, 2.0) {
            pixmap.stroke_path(
                &frame,
                &fg,
                &stroke,
                Transform::identity(),
                None,
            );
        }
        let mut pb = PathBuilder::new();
        pb.move_to(8.0, 13.5);
        pb.line_to(24.0, 13.5);
        if let Some(line) = pb.finish() {
            pixmap.stroke_path(
                &line,
                &fg,
                &stroke,
                Transform::identity(),
                None,
            );
        }
    } else if let Some(inner) = rounded_rect_path(10.0, 10.0, 12.0, 12.0, 6.0) {
        pixmap.stroke_path(&inner, &fg, &stroke, Transform::identity(), None);
    }

    let px = Pixels::new();
    px.set(size, size, pixmap.data().to_vec());
    px
}

fn rounded_rect_path(
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
) -> Option<tiny_skia::Path> {
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.quad_to(x + w, y, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.quad_to(x + w, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.quad_to(x, y + h, x, y + h - r);
    pb.line_to(x, y + r);
    pb.quad_to(x, y, x + r, y);
    pb.close();
    pb.finish()
}
