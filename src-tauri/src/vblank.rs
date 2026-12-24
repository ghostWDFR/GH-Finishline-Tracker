//! Frame rate of the window on Linux with the NVIDIA driver.
//!
//! WebKitGTK paces its frames (`requestAnimationFrame`, CSS and scroll animations) by waiting for
//! the screen's vertical blank with `drmWaitVBlank` from libdrm. The proprietary NVIDIA driver does
//! not support that call; WebKitGTK then falls back to a fixed 60 Hz timer, and a 120, 144 or
//! 165 Hz screen shows the interface at 60 frames a second.
//!
//! The call is made inside this process, so the program provides its own `drmWaitVBlank`: the
//! executable exports it (see `build.rs`), and the dynamic linker binds the WebKitGTK call to it
//! instead of to libdrm. It calls the real function first and only when the driver answers
//! "not supported" waits for the next frame itself, at the refresh rate of the display mode,
//! which the driver does report. Every other answer, and every other driver, is passed through
//! as it is.

#![allow(non_snake_case)]

use libc::{c_int, c_long, c_uint, c_ulong, c_void};
use parking_lot::Mutex;
use std::collections::HashMap;
use std::time::{Duration, Instant};

const DRM_VBLANK_RELATIVE: c_uint = 0x1;
const DRM_VBLANK_SECONDARY: c_uint = 0x2000_0000;
const DRM_VBLANK_HIGH_CRTC_MASK: c_uint = 0x0000_003e;
const DRM_VBLANK_HIGH_CRTC_SHIFT: c_uint = 1;

/// The display mode is read again after this long, so a change of the refresh rate is followed.
const MODE_KEPT: Duration = Duration::from_secs(2);

#[repr(C)]
#[derive(Clone, Copy)]
struct Request {
    kind: c_uint,
    sequence: c_uint,
    signal: c_ulong,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Reply {
    kind: c_uint,
    sequence: c_uint,
    tval_sec: c_long,
    tval_usec: c_long,
}

/// `drmVBlank` of `xf86drm.h`.
#[repr(C)]
pub union DrmVBlank {
    request: Request,
    reply: Reply,
}

/// `drmModeRes` of `xf86drmMode.h` (only the fields read here, in their places).
#[repr(C)]
struct ModeRes {
    count_fbs: c_int,
    fbs: *mut u32,
    count_crtcs: c_int,
    crtcs: *mut u32,
}

/// `drmModeModeInfo`.
#[repr(C)]
struct ModeInfo {
    clock: u32,
    hdisplay: u16,
    hsync_start: u16,
    hsync_end: u16,
    htotal: u16,
    hskew: u16,
    vdisplay: u16,
    vsync_start: u16,
    vsync_end: u16,
    vtotal: u16,
    vscan: u16,
    vrefresh: u32,
    flags: u32,
    kind: u32,
    name: [u8; 32],
}

/// `drmModeCrtc`.
#[repr(C)]
struct ModeCrtc {
    crtc_id: u32,
    buffer_id: u32,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    mode_valid: c_int,
    mode: ModeInfo,
    gamma_size: c_int,
}

type WaitFn = unsafe extern "C" fn(c_int, *mut DrmVBlank) -> c_int;
type GetResFn = unsafe extern "C" fn(c_int) -> *mut ModeRes;
type FreeResFn = unsafe extern "C" fn(*mut ModeRes);
type GetCrtcFn = unsafe extern "C" fn(c_int, u32) -> *mut ModeCrtc;
type FreeCrtcFn = unsafe extern "C" fn(*mut ModeCrtc);

/// A libdrm function, looked up in the libraries loaded after this program (libdrm is loaded by
/// WebKitGTK; the program itself does not link it).
unsafe fn next<T>(name: &[u8]) -> Option<T> {
    let f = libc::dlsym(libc::RTLD_NEXT, name.as_ptr().cast());
    if f.is_null() {
        None
    } else {
        Some(std::mem::transmute_copy::<*mut c_void, T>(&f))
    }
}

/// Frame period of each (device, CRTC index), with the moment it was read.
static PERIODS: Mutex<Option<HashMap<(c_int, c_uint), (Duration, Instant)>>> = Mutex::new(None);

/// Index of the CRTC a request is about, as encoded in its type.
fn crtc_index(kind: c_uint) -> c_uint {
    if kind & DRM_VBLANK_SECONDARY != 0 {
        1
    } else {
        (kind & DRM_VBLANK_HIGH_CRTC_MASK) >> DRM_VBLANK_HIGH_CRTC_SHIFT
    }
}

/// Length of one frame of a display mode: pixel clock (kHz) over the pixels of a whole frame.
fn frame_period(clock_khz: u32, htotal: u16, vtotal: u16) -> Option<Duration> {
    let pixels = u64::from(htotal) * u64::from(vtotal);
    if clock_khz == 0 || pixels == 0 {
        return None;
    }
    let nanos = pixels * 1_000_000 / u64::from(clock_khz);
    // Between 500 and 24 frames a second: anything else is not a real display mode.
    (2_000_000..=41_666_667).contains(&nanos).then(|| Duration::from_nanos(nanos))
}

unsafe fn read_period(fd: c_int, index: c_uint) -> Option<Duration> {
    let get_res: GetResFn = next(b"drmModeGetResources\0")?;
    let free_res: FreeResFn = next(b"drmModeFreeResources\0")?;
    let get_crtc: GetCrtcFn = next(b"drmModeGetCrtc\0")?;
    let free_crtc: FreeCrtcFn = next(b"drmModeFreeCrtc\0")?;
    let res = get_res(fd);
    if res.is_null() {
        return None;
    }
    let id = ((index as c_int) < (*res).count_crtcs).then(|| *(*res).crtcs.add(index as usize));
    free_res(res);
    let crtc = get_crtc(fd, id?);
    if crtc.is_null() {
        return None;
    }
    let mode = &(*crtc).mode;
    let period = if (*crtc).mode_valid != 0 { frame_period(mode.clock, mode.htotal, mode.vtotal) } else { None };
    free_crtc(crtc);
    period
}

fn period(fd: c_int, index: c_uint) -> Option<Duration> {
    let mut map = PERIODS.lock();
    let map = map.get_or_insert_with(HashMap::new);
    if let Some((p, at)) = map.get(&(fd, index)) {
        if at.elapsed() < MODE_KEPT {
            return Some(*p);
        }
    }
    let p = unsafe { read_period(fd, index) }?;
    map.insert((fd, index), (p, Instant::now()));
    Some(p)
}

fn monotonic() -> Duration {
    let mut t = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut t) };
    Duration::new(t.tv_sec as u64, t.tv_nsec as u32)
}

/// The moment of the frame `ahead` frames after `now`, on a grid of `period`.
fn next_frame(now: Duration, period: Duration, ahead: u32) -> Duration {
    let p = period.as_nanos();
    let n = now.as_nanos() / p + u128::from(ahead);
    Duration::from_nanos((n * p) as u64)
}

/// Stands in for libdrm's `drmWaitVBlank` (see the module notes).
///
/// # Safety
/// Called by C code with a valid `drmVBlank` pointer, like the libdrm function.
#[no_mangle]
pub unsafe extern "C" fn drmWaitVBlank(fd: c_int, vbl: *mut DrmVBlank) -> c_int {
    let Some(real) = next::<WaitFn>(b"drmWaitVBlank\0") else {
        *libc::__errno_location() = libc::ENOSYS;
        return -1;
    };
    let request = (*vbl).request;
    let ret = real(fd, vbl);
    if ret == 0 || *libc::__errno_location() != libc::EOPNOTSUPP || request.kind & DRM_VBLANK_RELATIVE == 0 {
        return ret;
    }
    let Some(period) = period(fd, crtc_index(request.kind)) else {
        *libc::__errno_location() = libc::EOPNOTSUPP;
        return ret;
    };
    let mut at = monotonic();
    if request.sequence > 0 {
        at = next_frame(at, period, request.sequence);
        let until = libc::timespec { tv_sec: at.as_secs() as _, tv_nsec: at.subsec_nanos() as _ };
        while libc::clock_nanosleep(libc::CLOCK_MONOTONIC, libc::TIMER_ABSTIME, &until, std::ptr::null_mut()) == libc::EINTR {}
    }
    (*vbl).reply = Reply {
        kind: request.kind,
        sequence: (at.as_nanos() / period.as_nanos()) as c_uint,
        tval_sec: at.as_secs() as c_long,
        tval_usec: at.subsec_micros() as c_long,
    };
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crtc_from_request_type() {
        assert_eq!(crtc_index(DRM_VBLANK_RELATIVE), 0);
        assert_eq!(crtc_index(DRM_VBLANK_RELATIVE | DRM_VBLANK_SECONDARY), 1);
        assert_eq!(crtc_index(DRM_VBLANK_RELATIVE | (2 << DRM_VBLANK_HIGH_CRTC_SHIFT)), 2);
        assert_eq!(crtc_index(DRM_VBLANK_RELATIVE | (5 << DRM_VBLANK_HIGH_CRTC_SHIFT)), 5);
    }

    #[test]
    fn period_of_display_modes() {
        // 1920x1080 at 165 Hz (CVT reduced blanking) and the usual 60 Hz mode.
        let p = frame_period(392_620, 2080, 1144).unwrap();
        assert!((6_050_000..6_070_000).contains(&p.as_nanos()), "{p:?}");
        let p = frame_period(148_500, 2200, 1125).unwrap();
        assert!((16_660_000..16_670_000).contains(&p.as_nanos()), "{p:?}");
        assert_eq!(frame_period(0, 2200, 1125), None);
        assert_eq!(frame_period(148_500, 0, 1125), None);
    }

    #[test]
    fn frames_fall_on_the_grid() {
        let p = Duration::from_millis(10);
        assert_eq!(next_frame(Duration::from_millis(1234), p, 1), Duration::from_millis(1240));
        assert_eq!(next_frame(Duration::from_millis(1240), p, 1), Duration::from_millis(1250));
        assert_eq!(next_frame(Duration::from_millis(1234), p, 3), Duration::from_millis(1260));
    }
}
