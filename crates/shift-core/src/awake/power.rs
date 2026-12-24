//! A kernel-owned request, held by the tray process, independent of MCP clients.
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use windows::{
    Win32::{
        Foundation::HANDLE,
        System::{
            Power::{
                PowerClearRequest, PowerCreateRequest, PowerRequestSystemRequired, PowerSetRequest,
            },
            SystemServices::POWER_REQUEST_CONTEXT_VERSION,
            Threading::{POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT, REASON_CONTEXT_0},
        },
    },
    core::PWSTR,
};

pub(super) struct Request(OwnedHandle);

impl Request {
    pub(super) fn acquire() -> windows::core::Result<Self> {
        let mut reason: Vec<u16> = "ShiftApp · Не засыпать".encode_utf16().chain([0]).collect();
        let context = REASON_CONTEXT {
            Version: POWER_REQUEST_CONTEXT_VERSION,
            Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING,
            Reason: REASON_CONTEXT_0 {
                SimpleReasonString: PWSTR(reason.as_mut_ptr()),
            },
        };
        // SAFETY: Windows copies the terminated reason during creation. Only a valid,
        // newly allocated handle is transferred. Set failure also closes the handle.
        unsafe {
            let handle = PowerCreateRequest(&context)?;
            let owned = OwnedHandle::from_raw_handle(handle.0);
            PowerSetRequest(handle, PowerRequestSystemRequired)?;
            Ok(Self(owned))
        }
    }
}

impl Drop for Request {
    fn drop(&mut self) {
        // SAFETY: one clear per successful set, then OwnedHandle closes even if
        // Windows already revoked the request on explicit sleep.
        unsafe {
            let _ = PowerClearRequest(HANDLE(self.0.as_raw_handle()), PowerRequestSystemRequired);
        }
    }
}
