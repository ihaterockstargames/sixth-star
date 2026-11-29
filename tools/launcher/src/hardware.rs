//! What this PC has, and what the launcher suggests from it.

/// The PC as the launcher sees it.
#[derive(Clone, Debug, Default)]
pub struct Hardware {
    /// The graphics card with the most memory of its own.
    pub gpu: String,
    pub vram_mb: u64,
    pub nvidia: bool,
    /// GeForce RTX 40 or later: DLSS frame generation is NVIDIA's for these.
    pub rtx40_or_later: bool,
    /// GeForce RTX of any series: DLSS upscaling.
    pub rtx: bool,
    pub ram_mb: u64,
    pub threads: usize,
}

pub fn probe() -> Hardware {
    let mut hw = Hardware {
        threads: std::thread::available_parallelism().map_or(4, |n| n.get()),
        ..Hardware::default()
    };
    // SAFETY: a plain query into our own struct.
    unsafe {
        use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
        let mut status = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        if GlobalMemoryStatusEx(&mut status).is_ok() {
            hw.ram_mb = status.ullTotalPhys >> 20;
        }
    }
    // SAFETY: DXGI's own enumeration; every interface is released when dropped.
    unsafe {
        use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIFactory1};
        if let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() {
            let mut i = 0;
            while let Ok(adapter) = factory.EnumAdapters1(i) {
                i += 1;
                let Ok(desc) = adapter.GetDesc1() else { continue };
                if desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
                    continue;
                }
                let vram = desc.DedicatedVideoMemory as u64 >> 20;
                if vram <= hw.vram_mb {
                    continue;
                }
                let len = desc.Description.iter().position(|&c| c == 0).unwrap_or(desc.Description.len());
                hw.gpu = String::from_utf16_lossy(&desc.Description[..len]).trim().to_owned();
                hw.vram_mb = vram;
                hw.nvidia = desc.VendorId == 0x10de;
            }
        }
    }
    let series = rtx_series(&hw.gpu);
    hw.rtx = hw.nvidia && series.is_some();
    hw.rtx40_or_later = hw.nvidia && series.is_some_and(|s| s >= 40);
    hw
}

/// The series of a GeForce RTX name: 20, 30, 40, 50.
fn rtx_series(name: &str) -> Option<u32> {
    let at = name.find("RTX")? + 3;
    let digits: String = name[at..].trim_start().chars().take_while(char::is_ascii_digit).collect();
    let n: u32 = digits.parse().ok()?;
    Some(if n >= 1000 { n / 100 } else { n / 10 })
}

/// What the launcher suggests for this PC, and why.
pub struct Suggestion {
    pub series_s: bool,
    pub pipeline_workers: u32,
    pub card_buffers_min_kb: u32,
    pub notes: Vec<String>,
}

pub fn suggest(hw: &Hardware) -> Suggestion {
    let mut notes = Vec::new();
    let series_s = hw.vram_mb <= 10 * 1024;
    notes.push(if series_s {
        format!("{} MB of video memory: the Series S profile (1280x720 inside) fits; Series X fills the card.", hw.vram_mb)
    } else {
        format!("{} MB of video memory: the Series X profile fits.", hw.vram_mb)
    });
    // Pipeline compiles hold the driver's compiler memory; with 32 GB or less a
    // dozen at once ran the system's commit out while a first scene loaded.
    let pipeline_workers = if hw.ram_mb <= 33 * 1024 {
        notes.push(format!("{} GB of RAM: fewer pipeline compiles at once, so loading does not run memory out.", hw.ram_mb.div_ceil(1024)));
        (hw.threads as u32 / 2).clamp(2, 6)
    } else {
        (hw.threads as u32 * 2 / 3).clamp(2, 12)
    };
    if hw.rtx40_or_later {
        notes.push("RTX 40 or later: DLSS frame generation is available.".into());
    } else if hw.nvidia {
        notes.push("NVIDIA without DLSS frame generation (it is RTX 40 and later): AMD FSR 3 frame generation (2x) is the option.".into());
    } else {
        notes.push("Not NVIDIA: no DLSS; AMD FSR 3 frame generation (2x) is the option.".into());
    }
    notes.push(
        "Frame generation shows more frames than are rendered: the title still reacts at the rendered rate, with a little more delay. \
         Where the CPU is the limit (the card waits for it), DLSS upscaling gains little: it saves the card's work."
            .into(),
    );
    Suggestion { series_s, pipeline_workers, card_buffers_min_kb: 64, notes }
}

#[cfg(test)]
mod tests {
    #[test]
    fn rtx_series_from_names() {
        assert_eq!(super::rtx_series("NVIDIA GeForce RTX 3070"), Some(30));
        assert_eq!(super::rtx_series("NVIDIA GeForce RTX 4060 Laptop GPU"), Some(40));
        assert_eq!(super::rtx_series("NVIDIA GeForce RTX 5070 Ti"), Some(50));
        assert_eq!(super::rtx_series("AMD Radeon RX 7900 XTX"), None);
    }
}
