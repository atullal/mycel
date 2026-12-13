//! Binary H.264 frames use the same UiFrame format on every platform.
use std::ffi::{CStr, c_char};
use std::ptr;

use anyhow::{Result, ensure};
use mycel_node::call::{CallPhase, Direction};
use mycel_node::video::UiFrame;
#[cfg(not(any(target_os = "ios", target_os = "macos")))]
use mycel_node::video::{UiSource, wire};
use tokio::sync::broadcast::{Receiver, error::TryRecvError};

use crate::NativeNode;

pub(super) struct Subscription {
    call: String,
    frames: Receiver<UiFrame>,
}

impl NativeNode {
    fn media_call(&self, id: &str) -> bool {
        self.node.call_status().iter().any(|c| {
            c.id == id
                && (matches!(c.state, CallPhase::Connecting | CallPhase::Active)
                    || (c.state == CallPhase::Ringing && c.direction == Direction::Outgoing))
        })
    }

    pub(super) fn subscribe_video(&self, id: &str) -> Result<()> {
        ensure!(self.media_call(id), "Answer or join the call to view video.");
        *self.video.lock().expect("video subscription") =
            Some(Subscription { call: id.to_owned(), frames: self.node.video_frames() });
        Ok(())
    }

    pub(super) fn unsubscribe_video(&self, id: &str) {
        let mut slot = self.video.lock().expect("video subscription");
        if slot.as_ref().is_some_and(|s| s.call == id) {
            slot.take();
        }
    }

    pub(super) fn next_frame(&self, id: &str) -> Option<Vec<u8>> {
        let mut slot = self.video.lock().expect("video subscription");
        let subscription = slot.as_mut().filter(|s| s.call == id)?;
        loop {
            match subscription.frames.try_recv() {
                Ok(f) if self.media_call(id) => return Some(f.encode()),
                Ok(_) => {
                    slot.take();
                    return None;
                }
                Err(TryRecvError::Lagged(_)) => continue,
                Err(_) => return None,
            }
        }
    }

    #[cfg(not(any(target_os = "ios", target_os = "macos")))]
    pub(super) fn camera_active(&self, id: &str) -> bool {
        self.video.lock().expect("video subscription").as_ref().is_some_and(|s| s.call == id)
            && mycel_node::video::web::camera_on()
            && self.media_call(id)
    }

    #[cfg(not(any(target_os = "ios", target_os = "macos")))]
    pub(super) fn push_frame(&self, id: &str, bytes: &[u8], number: u64) -> bool {
        if bytes.len() > MAX_PACKET || !self.camera_active(id) {
            return false;
        }
        let Ok(ui) = UiFrame::decode(bytes) else {
            return false;
        };
        let f = ui.frame;
        if ui.source != UiSource::Local
            || f.width == 0
            || f.height == 0
            || f.width > 4096
            || f.height > 4096
            || f.data.len() > wire::MAX_FRAME
            || f.config.as_ref().is_some_and(|c| c.len() > wire::MAX_CONFIG)
        {
            return false;
        }
        mycel_node::video::web::submit_frame(f, Some(number))
    }
}

#[cfg(not(any(target_os = "ios", target_os = "macos")))]
pub(super) const MAX_PACKET: usize = wire::UI_HEADER_LEN + wire::MAX_CONFIG + wire::MAX_FRAME;

/// # Safety
/// The handle and NUL-terminated call are valid; len points to a writable usize.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mycel_native_video_next(
    node: *const NativeNode,
    call: *const c_char,
    len: *mut usize,
) -> *mut u8 {
    if node.is_null() || call.is_null() || len.is_null() {
        return ptr::null_mut();
    }
    unsafe { *len = 0 };
    let Ok(call) = (unsafe { CStr::from_ptr(call) }).to_str() else {
        return ptr::null_mut();
    };
    let Some(bytes) = (unsafe { &*node }).next_frame(call) else {
        return ptr::null_mut();
    };
    let bytes = bytes.into_boxed_slice();
    unsafe { *len = bytes.len() };
    Box::into_raw(bytes).cast::<u8>()
}

/// # Safety
/// Pass a non-null frame and its original length from video_next exactly once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mycel_native_video_free(bytes: *mut u8, len: usize) {
    if !bytes.is_null() {
        drop(unsafe { Box::from_raw(ptr::slice_from_raw_parts_mut(bytes, len)) });
    }
}

/// # Safety
/// The handle and call are valid. The frame is readable for len bytes.
#[cfg(not(any(target_os = "ios", target_os = "macos")))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mycel_native_video_push(
    node: *const NativeNode,
    call: *const c_char,
    data: *const u8,
    len: usize,
    number: u64,
) -> bool {
    if node.is_null() || call.is_null() || data.is_null() || len > MAX_PACKET {
        return false;
    }
    let Ok(call) = (unsafe { CStr::from_ptr(call) }).to_str() else {
        return false;
    };
    unsafe { (&*node).push_frame(call, std::slice::from_raw_parts(data, len), number) }
}
