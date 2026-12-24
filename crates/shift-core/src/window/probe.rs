//! A native menu can dispatch messages without going through App::handle.
//! Keep the acknowledgement in the window procedure, independent of the UI model.
use super::{HWND, LPARAM, PROBE, PostMessageW, WPARAM};
use std::{
    cell::RefCell,
    sync::{Arc, Mutex, Weak},
    time::{Duration, Instant},
};

thread_local! {
    static RECEIVER: RefCell<Weak<Mutex<Flight>>> = const {RefCell::new(Weak::new())};
}

#[derive(Default)]
struct Flight {
    id: usize,
    sent: Option<Instant>,
    answer: Option<u64>,
}

impl Flight {
    fn next(&mut self, now: Instant) -> (Option<u64>, Option<usize>) {
        let lag = match (self.sent, self.answer.take()) {
            (_, Some(ms)) => Some(ms),
            (Some(at), None) => {
                let elapsed = now.saturating_duration_since(at);
                let ms = Some(elapsed.as_millis() as u64);
                if elapsed < Duration::from_secs(4) {
                    return (ms, None);
                }
                // Supersede a lost ping. A truly blocked window still reads as slow.
                ms
            }
            (None, None) => None,
        };
        self.id = self.id.wrapping_add(1).max(1);
        self.sent = Some(now);
        (lag, Some(self.id))
    }

    fn reply(&mut self, id: usize, now: Instant) {
        if id == self.id
            && let Some(sent) = self.sent.take()
        {
            self.answer = Some(now.saturating_duration_since(sent).as_millis() as u64);
        }
    }
}

pub(crate) struct Probe(Arc<Mutex<Flight>>);
impl Probe {
    /// Bind on the single window thread, then move the sender to the sampler.
    pub fn bind() -> Self {
        let flight = Arc::new(Mutex::new(Flight::default()));
        RECEIVER.set(Arc::downgrade(&flight));
        Self(flight)
    }
    fn poll(&self, address: isize, now: Instant) -> Option<u64> {
        let (lag, id) = self.0.lock().unwrap_or_else(|e| e.into_inner()).next(now);
        if let Some(id) = id {
            // SAFETY: only a sequence number crosses the queue, never a pointer or lock.
            if unsafe { PostMessageW(Some(HWND(address as *mut _)), PROBE, WPARAM(id), LPARAM(0)) }
                .is_err()
            {
                self.0.lock().unwrap_or_else(|e| e.into_inner()).sent = None;
            }
        }
        lag
    }
    pub fn sample(&self, address: isize) -> Option<u64> {
        self.poll(address, Instant::now())
    }
}

pub(super) fn acknowledge(id: usize) {
    if let Some(flight) = RECEIVER.with_borrow(Weak::upgrade) {
        flight
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .reply(id, Instant::now());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::WindowsAndMessaging::*;

    #[test]
    fn lost_reply_expires_without_accepting_stale_or_duplicate_responses() {
        let mut f = Flight::default();
        let now = Instant::now();
        let at = |ms| now + Duration::from_millis(ms);
        assert_eq!(f.next(now), (None, Some(1)));
        assert_eq!(f.next(at(2000)), (Some(2000), None));
        assert_eq!(f.next(at(4000)), (Some(4000), Some(2)));
        f.reply(1, at(4001));
        assert!(f.answer.is_none());
        f.reply(2, at(4010));
        f.reply(2, at(4018));
        assert_eq!(f.next(at(6000)), (Some(10), Some(3)));
    }

    #[test]
    fn nested_dispatch_and_a_dropped_message_recover_on_the_real_window() {
        let window = crate::window::Window::create().unwrap();
        let probe = Probe::bind();
        let address = window.0.0 as isize;
        let take = || {
            let mut msg = MSG::default();
            // SAFETY: only dequeue this test window's private heartbeat.
            assert!(
                unsafe { PeekMessageW(&mut msg, Some(window.0), PROBE, PROBE, PM_REMOVE) }
                    .as_bool()
            );
            msg
        };
        let start = Instant::now();
        assert_eq!(probe.poll(address, start), None);
        let dropped = take();
        assert_eq!(
            probe.poll(address, start + Duration::from_secs(5)),
            Some(5000)
        );
        let next = take();
        // SAFETY: simulate a nested message pump that skips App::handle.
        unsafe {
            DispatchMessageW(&dropped);
        }
        assert!(probe.0.lock().unwrap().answer.is_none());
        unsafe {
            DispatchMessageW(&next);
        }
        assert_eq!(probe.poll(address, start + Duration::from_secs(7)), Some(0));
        take();
    }
}
