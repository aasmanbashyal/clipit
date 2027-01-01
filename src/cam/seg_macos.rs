//! macOS 12 and later: the person mask from Vision's
//! `VNGeneratePersonSegmentationRequest` (balanced quality, one byte a
//! pixel), the same request reused from one picture to the next (Vision
//! keeps it steady across frames). It takes the camera thread's small
//! RGBA picture ([`SegInput`]) as a `CGImage`; the mask's square is cut
//! out as for the MediaPipe model ([`super::seg::crop_square`]). Older
//! systems have no such request: the MediaPipe model is used (downloaded
//! on first use).

use super::seg::{crop_square, SegInput, Segment, SqMask};
use crate::macos_objc::{array, items, load, new_obj, Id, Pool};
use crate::wind::{msg0, msg1, msg2, objc_cls, objc_sel};
use core::ffi::c_void;

/// `VNGeneratePersonSegmentationRequestQualityLevelBalanced`.
const BALANCED: usize = 1;
/// `kCVPixelFormatType_OneComponent8` ('L008').
const ONE_COMPONENT_8: u32 = 0x4C30_3038;

const VISION: &core::ffi::CStr = c"/System/Library/Frameworks/Vision.framework/Vision";

/// Whether this macOS has Vision's person segmentation (12+).
pub fn available() -> bool {
    static HAVE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *HAVE.get_or_init(|| {
        load(VISION);
        !objc_cls(c"VNGeneratePersonSegmentationRequest").is_null() && !objc_cls(c"VNImageRequestHandler").is_null()
    })
}

/// Vision's person segmentation, one request kept for the stream.
pub struct Vision {
    req: Id,
    mask: Vec<f32>,
}

// The request is used from the segmentation thread alone.
unsafe impl Send for Vision {}

impl Vision {
    pub fn new() -> Option<Vision> {
        if !available() {
            return None;
        }
        let _pool = Pool::new();
        unsafe {
            let req = new_obj(objc_cls(c"VNGeneratePersonSegmentationRequest"))?;
            let _: () = msg1(req.ptr(), objc_sel(c"setQualityLevel:"), BALANCED);
            let _: () = msg1(req.ptr(), objc_sel(c"setOutputPixelFormat:"), ONE_COMPONENT_8);
            Some(Vision { req, mask: Vec::new() })
        }
    }
}

impl Segment for Vision {
    fn input_size(&self) -> (usize, usize) {
        (256, 144)
    }

    fn segment(&mut self, input: &SegInput, out: &mut SqMask) -> bool {
        let Some(sq) = input.sq else { return false };
        let (iw, ih) = (input.w, input.h);
        if iw == 0 || ih == 0 || input.rgba.len() != iw * ih * 4 {
            return false;
        }
        let Ok(m) = crate::rec::macos::media::media() else { return false };
        let _pool = Pool::new();
        unsafe {
            let Some(handler) = crate::macos_image::vision_handler(iw, input.rgba.clone()) else { return false };
            let mut err: *mut c_void = core::ptr::null_mut();
            let ok: i8 = msg2(handler.ptr(), objc_sel(c"performRequests:error:"), array(&[self.req.ptr()]), &mut err as *mut *mut c_void);
            if ok == 0 {
                return false;
            }
            let results: *mut c_void = msg0(self.req.ptr(), objc_sel(c"results"));
            let Some(&obs) = items(results).first() else { return false };
            let pb: *mut c_void = msg0(obs, objc_sel(c"pixelBuffer"));
            if pb.is_null() {
                return false;
            }
            const READ_ONLY: u64 = 1;
            if (m.cv.CVPixelBufferLockBaseAddress)(pb, READ_ONLY) != 0 {
                return false;
            }
            let (w, h) = ((m.cv.CVPixelBufferGetWidth)(pb), (m.cv.CVPixelBufferGetHeight)(pb));
            let (base, stride) = ((m.cv.CVPixelBufferGetBaseAddress)(pb), (m.cv.CVPixelBufferGetBytesPerRow)(pb));
            let ok = !base.is_null() && w > 0 && h > 0 && stride >= w;
            if ok {
                let bytes = std::slice::from_raw_parts(base, stride * (h - 1) + w);
                self.mask.clear();
                for y in 0..h {
                    self.mask.extend(bytes[y * stride..][..w].iter().map(|&b| b as f32 * (1.0 / 255.0)));
                }
            }
            (m.cv.CVPixelBufferUnlockBaseAddress)(pb, READ_ONLY);
            if !ok {
                return false;
            }
            crop_square(&self.mask, (w, h), (iw, ih), sq, out);
            true
        }
    }
}

#[cfg(test)]
#[test]
#[ignore = "runs the system Vision engine on a synthetic frame"]
fn vision_segments_synthetic_frame() {
    let frame = super::CamFrame { w: 256, h: 144, bgra: [30, 50, 90, 255].repeat(256 * 144), note: None };
    let mut input = SegInput::default();
    input.prepare(&frame, 256, 144);
    let mut mask = SqMask::default();
    let mut vision = Vision::new().expect("Vision person segmentation");
    assert!(vision.segment(&input, &mut mask));
    assert!(mask.n > 0 && mask.v.len() == mask.n * mask.n);
    assert!(mask.v.iter().all(|v| (0.0..=1.0).contains(v)));
}
