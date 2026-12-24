//! Optional telemetry from NVML device 0. The recording thread owns the driver session.
use std::{ffi::c_void, mem, ptr};
use windows::{
    Win32::{
        Foundation::{FreeLibrary, HMODULE},
        System::{
            LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
            SystemInformation::GetSystemDirectoryW,
        },
    },
    core::{PCWSTR, s},
};

#[derive(Debug, Default, Clone, serde::Serialize)]
pub(crate) struct GpuReading {
    pub gpu_pct: Option<u32>,
    pub gpu_temp_c: Option<u32>,
    pub vram_used_mib: Option<u64>,
    pub vram_total_mib: Option<u64>,
}

// C layouts and unversioned memory-query ABI from NVIDIA's nvml.h.
#[repr(C)]
#[derive(Default)]
struct Utilization {
    gpu: u32,
    memory: u32,
}

#[repr(C)]
#[derive(Default)]
struct Memory {
    total: u64,
    free: u64,
    used: u64,
}

#[repr(C)]
struct Temperature {
    version: u32,
    sensor: i32,
    celsius: i32,
}

type Device = *mut c_void;
type Lifecycle = unsafe extern "C" fn() -> i32;
type ByIndex = unsafe extern "C" fn(u32, *mut Device) -> i32;
type Query<T> = unsafe extern "C" fn(Device, *mut T) -> i32;
type LegacyTemperature = unsafe extern "C" fn(Device, i32, *mut u32) -> i32;

struct Driver(HMODULE);

impl Driver {
    fn load() -> Option<Self> {
        let mut path = [0u16; 260];
        // SAFETY: the API receives the exact buffer capacity and reports UTF-16 units.
        let len = unsafe { GetSystemDirectoryW(Some(&mut path)) } as usize;
        if len == 0 || len >= path.len() {
            return None;
        }
        let mut name = path[..len].to_vec();
        name.extend("\\nvml.dll\0".encode_utf16());
        // SAFETY: use an absolute, terminated system path and restrict dependency lookup.
        unsafe { LoadLibraryExW(PCWSTR(name.as_ptr()), None, LOAD_LIBRARY_SEARCH_SYSTEM32) }
            .ok()
            .map(Self)
    }
}

impl Drop for Driver {
    fn drop(&mut self) {
        // SAFETY: this owns exactly one reference, released after the last NVML call.
        unsafe {
            let _ = FreeLibrary(self.0);
        }
    }
}

struct Session {
    _driver: Driver,
    shutdown: Lifecycle,
    device: Device,
    usage: Option<Query<Utilization>>,
    memory: Option<Query<Memory>>,
    temperature: Option<Query<Temperature>>,
    legacy: Option<LegacyTemperature>,
}

impl Session {
    fn open() -> Option<Self> {
        let driver = Driver::load()?;
        macro_rules! symbol {
            ($name:literal, $signature:ty) => {{
                // SAFETY: each literal below is paired with its signature from nvml.h.
                // The owning module outlives the resolved symbols, including shutdown.
                unsafe {
                    GetProcAddress(driver.0, s!($name)).map(|f| {
                        mem::transmute::<unsafe extern "system" fn() -> isize, $signature>(f)
                    })
                }
            }};
        }
        let init = symbol!("nvmlInit_v2", Lifecycle)?;
        let shutdown = symbol!("nvmlShutdown", Lifecycle)?;
        let device_at = symbol!("nvmlDeviceGetHandleByIndex_v2", ByIndex)?;
        // SAFETY: the loaded library is live. No shutdown is due on failed initialization.
        if unsafe { init() } != 0 {
            return None;
        }
        let mut session = Self {
            shutdown,
            device: ptr::null_mut(),
            usage: symbol!("nvmlDeviceGetUtilizationRates", Query<Utilization>),
            memory: symbol!("nvmlDeviceGetMemoryInfo", Query<Memory>),
            temperature: symbol!("nvmlDeviceGetTemperatureV", Query<Temperature>),
            legacy: symbol!("nvmlDeviceGetTemperature", LegacyTemperature),
            _driver: driver,
        };
        // SAFETY: session owns successful initialization and a writable handle slot.
        if unsafe { device_at(0, &mut session.device) } != 0 || session.device.is_null() {
            return None;
        }
        Some(session)
    }

    fn temperature(&self) -> Option<u32> {
        let mut value = Temperature {
            version: (1 << 24) | size_of::<Temperature>() as u32,
            sensor: 0, // NVML_TEMPERATURE_GPU
            celsius: 0,
        };
        // SAFETY: the device is live and both calls use their respective C output types.
        unsafe {
            if let Some(get) = self.temperature
                && get(self.device, &mut value) == 0
            {
                return u32::try_from(value.celsius).ok();
            }
            let mut degrees = 0;
            (self.legacy?(self.device, 0, &mut degrees) == 0).then_some(degrees)
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // SAFETY: exactly one successful init preceded construction. Driver drops next.
        unsafe {
            (self.shutdown)();
        }
    }
}

pub(super) struct Gpu(Option<Session>);

impl Gpu {
    pub(super) fn new() -> Self {
        Self(Session::open())
    }

    pub(super) fn sample(&self) -> GpuReading {
        let Some(s) = &self.0 else {
            return GpuReading::default();
        };
        let mut usage = Utilization::default();
        let mut memory = Memory::default();
        // SAFETY: s owns the device session and each pointer targets its full C layout.
        let (used, measured) = unsafe {
            (
                s.usage.is_some_and(|get| get(s.device, &mut usage) == 0),
                s.memory.is_some_and(|get| get(s.device, &mut memory) == 0),
            )
        };
        GpuReading {
            gpu_pct: (used && usage.gpu <= 100).then_some(usage.gpu),
            gpu_temp_c: s.temperature().filter(|&c| c <= 150),
            vram_used_mib: measured.then_some(memory.used >> 20),
            vram_total_mib: measured.then_some(memory.total >> 20),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_driver_is_not_zero_usage() {
        let reading = serde_json::to_value(Gpu(None).sample()).unwrap();
        assert!(reading.as_object().unwrap().values().all(|v| v.is_null()));
    }

    #[test]
    #[ignore = "requires a local NVIDIA GPU with NVML and a temperature sensor"]
    fn probe_nvidia() {
        for _ in 0..2 {
            let reading = Gpu::new().sample();
            println!("{reading:?}");
            assert!(reading.gpu_pct.unwrap() <= 100);
            assert!(reading.gpu_temp_c.unwrap() > 0);
            assert!(reading.vram_used_mib.unwrap() <= reading.vram_total_mib.unwrap());
        }
    }
}
