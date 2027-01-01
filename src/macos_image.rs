//! Core Graphics images shared by the overlay, OCR and camera segmentation.
//! Each data provider owns a reference to its pixels until the last native
//! consumer releases it. A subsequent writer gets private pixels via Arc.

use crate::macos_objc::{Id, dict};
use crate::wind::{msg0, msg2, objc_cls, objc_sel};
use core::ffi::c_void;
use std::sync::Arc;

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGDataProviderCreateWithData(
        info: *mut c_void, data: *const c_void, size: usize,
        release: unsafe extern "C" fn(*mut c_void, *const c_void, usize),
    ) -> *mut c_void;
    fn CGDataProviderRelease(provider: *mut c_void);
    fn CGColorSpaceCreateDeviceRGB() -> *mut c_void;
    fn CGColorSpaceRelease(space: *mut c_void);
    fn CGImageCreate(
        width: usize, height: usize, bits: usize, pixel_bits: usize, stride: usize,
        space: *mut c_void, info: u32, provider: *mut c_void, decode: *const f64,
        interpolate: bool, intent: i32,
    ) -> *mut c_void;
    fn CGImageRelease(image: *mut c_void);
}

/// 32Big | alphaNoneSkipLast. Screenshots are opaque, so the fourth
/// byte can be ignored without scanning or rewriting the source.
pub const RGBX: u32 = (4 << 12) | 5;

struct Space(*mut c_void);
impl Drop for Space {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CGColorSpaceRelease(self.0) }
        }
    }
}

thread_local! {
    // Reuse this immutable color space across tiles and successive frames.
    static RGB: Space = Space(unsafe { CGColorSpaceCreateDeviceRGB() });
}

unsafe extern "C" fn release_pixels(owner: *mut c_void, _: *const c_void, _: usize) {
    unsafe { drop(Arc::from_raw(owner.cast::<Vec<u8>>())) }
}

pub struct Image(*mut c_void);

impl Image {
    pub fn new(width: usize, info: u32, interpolate: bool, pixels: Arc<Vec<u8>>) -> Option<Self> {
        let stride = width.checked_mul(4)?;
        let len = pixels.len();
        if stride == 0 || len == 0 || !len.is_multiple_of(stride) {
            return None;
        }
        let space = RGB.with(|s| s.0);
        if space.is_null() {
            return None;
        }
        let data = pixels.as_ptr().cast();
        let owner = Arc::into_raw(pixels).cast_mut().cast();
        unsafe {
            let provider = CGDataProviderCreateWithData(owner, data, len, release_pixels);
            if provider.is_null() {
                release_pixels(owner, data, len);
                return None;
            }
            let image = CGImageCreate(width, len / stride, 8, 32, stride, space, info, provider, core::ptr::null(), interpolate, 0);
            CGDataProviderRelease(provider);
            if image.is_null() { None } else { Some(Self(image)) }
        }
    }

    pub fn ptr(&self) -> *mut c_void {
        self.0
    }
}

impl Drop for Image {
    fn drop(&mut self) {
        unsafe { CGImageRelease(self.0) }
    }
}

/// The caller loads Vision and owns an autorelease pool. The initializer
/// retains the image on success and consumes its allocation in either case.
pub fn vision_handler(width: usize, pixels: Arc<Vec<u8>>) -> Option<Id> {
    let image = Image::new(width, RGBX, true, pixels)?;
    unsafe {
        let alloc: *mut c_void = msg0(objc_cls(c"VNImageRequestHandler"), objc_sel(c"alloc"));
        Id::owned(msg2(alloc, objc_sel(c"initWithCGImage:options:"), image.ptr(), dict(&[])))
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_keeps_the_pixel_storage_alive() {
        let mut px = Arc::new(vec![1; 8]);
        assert!(Image::new(3, RGBX, false, px.clone()).is_none());
        assert!(Image::new(0, RGBX, false, px.clone()).is_none());
        let old = Arc::downgrade(&px);
        let img = Image::new(2, RGBX, false, px.clone()).unwrap();
        Arc::make_mut(&mut px)[0] = 42;
        assert_eq!(old.upgrade().expect("pixels retained")[0], 1);
        drop(img);
        assert!(old.upgrade().is_none());
    }
}
