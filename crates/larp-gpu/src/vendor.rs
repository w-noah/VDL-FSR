//! Minimal host policy used by the ray-tracing code ported from VODKA 0.8.1.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Vendor {
    Nvidia,
    Amd,
    Intel,
    Other(u32),
}

pub(crate) struct HostPolicy {
    pub drop_unbuilt_rt: bool,
    pub keep_blas_compaction: bool,
    pub compact_prebuilt_rt: bool,
    pub keep_updatable_rt_whole: bool,
    pub order_rt_position_copies: bool,
}

impl HostPolicy {
    pub(crate) fn defaults(
        vendor: Vendor,
        _device_id: u32,
        _name: &str,
        wine: bool,
        _umd: impl FnOnce() -> Option<u64>,
    ) -> Self {
        let amd = vendor == Vendor::Amd;
        let native_nvidia = vendor == Vendor::Nvidia && !wine;
        let nvidia_wine = vendor == Vendor::Nvidia && wine;
        Self {
            drop_unbuilt_rt: drop_unbuilt_for(amd, std::env::var("LARP_DROP_UNBUILT_RT").ok().as_deref()),
            keep_blas_compaction: amd,
            compact_prebuilt_rt: match std::env::var("LARP_RT_COMPACT_PREBUILT").ok().as_deref().map(str::trim) {
                Some("0") => false,
                Some("1") => true,
                _ => native_nvidia,
            },
            keep_updatable_rt_whole: nvidia_wine,
            order_rt_position_copies: nvidia_wine,
        }
    }

    pub(crate) fn keep_whole(&self, updatable: bool) -> bool {
        self.keep_updatable_rt_whole && updatable
    }

    pub(crate) fn order_position_copies(&self, copied: bool) -> bool {
        self.order_rt_position_copies && copied
    }
}

impl Vendor {
    fn from_id(id: u32) -> Self {
        match id {
            0x10de => Vendor::Nvidia,
            0x1002 => Vendor::Amd,
            0x8086 => Vendor::Intel,
            other => Vendor::Other(other),
        }
    }
}

/// The host device's policy, once the adapter is known.
static HOST: std::sync::OnceLock<HostPolicy> = std::sync::OnceLock::new();

/// Selects the policy from the host adapter (`Host::open`). Before it runs,
/// [`policy`] gives a neutral fallback that is not cached.
pub(crate) fn init(vendor_id: u32, device_id: u32, name: &str, wine: bool) -> &'static HostPolicy {
    HOST.get_or_init(|| HostPolicy::defaults(Vendor::from_id(vendor_id), device_id, name, wine, || None))
}

pub(crate) fn policy() -> &'static HostPolicy {
    static UNSELECTED: std::sync::OnceLock<HostPolicy> = std::sync::OnceLock::new();
    HOST.get().unwrap_or_else(|| UNSELECTED.get_or_init(|| HostPolicy::defaults(Vendor::Other(0), 0, "", false, || None)))
}

fn drop_unbuilt_for(amd: bool, asked: Option<&str>) -> bool {
    match asked.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
        Some("0" | "off" | "false") => false,
        Some("1" | "on" | "true") => true,
        _ => amd,
    }
}

pub(crate) fn rtas_copy_barrier() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        let asked = std::env::var("LARP_RTAS_COPY_BARRIER").ok();
        match asked.as_deref().map(str::trim).map(str::to_ascii_lowercase).as_deref() {
            Some("0" | "off" | "false") => false,
            Some("1" | "on" | "true") => true,
            _ => larp_shader::emit::host_is_wine(),
        }
    })
}
