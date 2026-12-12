//! Cancellable high-resolution sleeping.

use std::time::Duration;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows_sys::Win32::System::Threading::{
    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CreateEventW, CreateWaitableTimerExW, INFINITE,
    SetEvent, SetWaitableTimer, TIMER_ALL_ACCESS, WaitForMultipleObjects, WaitForSingleObject,
};

/// A manual-reset event that wakes every sleeper once set.
pub struct StopSignal(HANDLE);

// SAFETY: event handles may be used from any thread.
unsafe impl Send for StopSignal {}
unsafe impl Sync for StopSignal {}

impl StopSignal {
    pub fn new() -> Self {
        let handle = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
        assert!(!handle.is_null(), "CreateEventW failed");
        Self(handle)
    }

    pub fn set(&self) {
        unsafe {
            SetEvent(self.0);
        }
    }

    pub fn is_set(&self) -> bool {
        unsafe { WaitForSingleObject(self.0, 0) == WAIT_OBJECT_0 }
    }
}

impl Drop for StopSignal {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}

/// Sleeps with sub-millisecond accuracy (Windows 10 1803+), unlike `thread::sleep`.
pub struct Sleeper(HANDLE);

// SAFETY: timer handles may be used from any thread.
unsafe impl Send for Sleeper {}

impl Sleeper {
    pub fn new() -> Self {
        let mut handle = unsafe {
            CreateWaitableTimerExW(
                std::ptr::null(),
                std::ptr::null(),
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS,
            )
        };
        if handle.is_null() {
            handle = unsafe {
                CreateWaitableTimerExW(std::ptr::null(), std::ptr::null(), 0, TIMER_ALL_ACCESS)
            };
        }
        assert!(!handle.is_null(), "CreateWaitableTimerExW failed");
        Self(handle)
    }

    /// Returns `false` if `stop` was set before the time elapsed.
    pub fn sleep(&self, duration: Duration, stop: &StopSignal) -> bool {
        if duration.is_zero() {
            return !stop.is_set();
        }
        // Negative means relative, in 100 ns units.
        let due = -((duration.as_nanos() / 100).min(i64::MAX as u128) as i64);
        let handles = [stop.0, self.0];
        unsafe {
            SetWaitableTimer(self.0, &due, 0, None, std::ptr::null(), 0);
            WaitForMultipleObjects(2, handles.as_ptr(), 0, INFINITE) != WAIT_OBJECT_0
        }
    }
}

impl Drop for Sleeper {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn sleeps_and_cancels() {
        let sleeper = Sleeper::new();
        let stop = StopSignal::new();
        let start = Instant::now();
        assert!(sleeper.sleep(Duration::from_millis(20), &stop));
        assert!(start.elapsed() >= Duration::from_millis(19));
        stop.set();
        let start = Instant::now();
        assert!(!sleeper.sleep(Duration::from_secs(30), &stop));
        assert!(start.elapsed() < Duration::from_secs(1));
    }
}
