use serde::Serialize;

pub(crate) use crate::platform::detect;
pub(crate) use detect as for_diagnostics;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hardware {
    pub gpu: Option<String>,
    pub vendor_id: Option<u32>,
    pub vram_bytes: Option<usize>,
    pub logical_cores: usize,
    pub os: String,
    pub driver: Option<String>,
}

/// The game's memory tuning turned on by default on an RDNA 4 card: the
/// kept mip textures trimmed in steps with small ones last
/// (`LARP_SMART_TRIM`), and fine ones unseen for a second dropped early
/// (`LARP_VIEW_RESIDENCY`). From the jaxe fork, which turns them on for
/// RDNA 4 only. A value the player set in their environment wins.
pub const RDNA4_MEMORY_ENV: &[(&str, &str)] = &[("LARP_SMART_TRIM", "1"), ("LARP_VIEW_RESIDENCY", "1")];

/// Whether the adapter is an AMD RDNA 4 card: AMD's vendor ID and a name of
/// the RX 9000 series ("Radeon RX 9070 XT", "RX 9060 XT") or of the
/// workstation R9000 series ("Radeon AI PRO R9700").
pub fn is_rdna4(vendor_id: Option<u32>, gpu: Option<&str>) -> bool {
    if vendor_id != Some(0x1002) {
        return false;
    }
    let Some(gpu) = gpu else { return false };
    let upper = gpu.to_ascii_uppercase();
    // "RX" or "R" then optional spaces, then 9 and three more digits.
    let series = |prefix: &str| {
        upper.match_indices(prefix).any(|(at, _)| {
            let before_ok = upper[..at].chars().next_back().is_none_or(|c| !c.is_ascii_alphanumeric());
            let rest = upper[at + prefix.len()..].trim_start();
            let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
            before_ok && digits.len() == 4 && digits.starts_with('9')
        })
    };
    series("RX") || series("R")
}

/// Whether the adapter is an AMD Radeon RX 7000-series or older GPU (RDNA 3
/// and earlier). RDNA 4 (RX 9000 series) has its own tuning switch.
pub fn is_rx7000_or_older(vendor_id: Option<u32>, gpu: Option<&str>) -> bool {
    vendor_id == Some(0x1002) && gpu.is_some() && !is_rdna4(vendor_id, gpu)
}

/// The memory tuning defaults that `already_set` (the launcher's own
/// environment) does not set.
pub fn memory_tuning_defaults(already_set: impl Fn(&str) -> bool) -> Vec<(&'static str, &'static str)> {
    RDNA4_MEMORY_ENV
        .iter()
        .copied()
        .filter(|(key, _)| !already_set(key))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neural_rendering_receives_the_adapter_name_and_pci_vendor_even_without_a_driver_version() {
        for (name, vendor) in [
            (Some("NVIDIA GeForce RTX 2060"), Some(0x10de)),
            (Some("NVIDIA GeForce RTX 3070 Laptop GPU"), Some(0x10de)),
            (Some("NVIDIA GeForce RTX 4090 D"), Some(0x10de)),
            (Some("NVIDIA GeForce RTX 5070 Ti"), Some(0x10de)),
            (Some("NVIDIA GeForce GTX 1660"), Some(0x10de)),
            (Some("AMD Radeon RX 7900 XTX"), Some(0x1002)),
            (None, None),
        ] {
            let hardware = Hardware {
                gpu: name.map(str::to_owned),
                vendor_id: vendor,
                vram_bytes: None,
                logical_cores: 8,
                os: "Windows".into(),
                driver: None,
            };
            let json = serde_json::to_value(hardware).unwrap();
            assert_eq!(json["gpu"].as_str(), name);
            assert_eq!(json["vendorId"].as_u64(), vendor.map(u64::from));
        }
    }

    #[test]
    fn older_radeon_cards_get_the_second_memory_switch() {
        for (name, vendor, expected) in [
            ("AMD Radeon RX 7900 XTX", 0x1002, true),
            ("AMD Radeon RX 6800 XT", 0x1002, true),
            ("AMD Radeon RX 5700 XT", 0x1002, true),
            ("AMD Radeon RX 9070 XT", 0x1002, false),
            ("NVIDIA GeForce RTX 3070", 0x10de, false),
        ] {
            assert_eq!(is_rx7000_or_older(Some(vendor), Some(name)), expected, "{name}");
        }
        assert!(!is_rx7000_or_older(None, None));
    }
}
