// GPU detection from sysfs + the PCI ID database. No subprocesses: tools like vulkaninfo
// would wake a sleeping laptop dGPU, which costs time and power.

use std::fs;
use std::path::Path;

use memchr::memmem;

use crate::cache;
use crate::configloader::GpuDisplayMode;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct GpuInfo {
    pub integrated: Vec<String>,
    pub discrete: Vec<String>,
}

// ---- PCI ID database ----

fn pci_ids() -> Option<Vec<u8>> {
    ["/usr/share/hwdata/pci.ids", "/usr/share/misc/pci.ids", "/usr/share/pci.ids"].iter().find_map(|p| fs::read(p).ok())
}

// Look up (vendor name, device name) for lowercase hex ids, scanning only the vendor's block
fn pci_lookup(db: &[u8], vendor: &str, device: &str) -> (Option<String>, Option<String>) {
    let text = |b: &[u8]| String::from_utf8_lossy(b).trim().to_string();
    let line_at = |start: usize| {
        let end = memchr::memchr(b'\n', &db[start..]).map_or(db.len(), |e| start + e);
        &db[start..end]
    };

    let needle = format!("\n{vendor}  ");
    let Some(vpos) = memmem::find(db, needle.as_bytes()) else { return (None, None) };
    let vline = line_at(vpos + 1);
    let vendor_name = Some(text(&vline[6..]));

    // The vendor block ends at the next line that doesn't start with a tab
    let block_start = vpos + 1 + vline.len() + 1;
    let mut pos = block_start;
    let dev_prefix = format!("\t{device}  ");
    while pos < db.len() {
        let line = line_at(pos);
        if line.first().is_some_and(|&b| b != b'\t' && b != b'#') {
            break;
        }
        if line.starts_with(dev_prefix.as_bytes()) {
            return (vendor_name, Some(text(&line[dev_prefix.len()..])));
        }
        pos += line.len() + 1;
    }
    (vendor_name, None)
}

fn vendor_short(vendor_id: &str, vendor_name: Option<&str>) -> String {
    match vendor_id {
        "1002" => "AMD".into(),
        "10de" => "NVIDIA".into(),
        "8086" => "Intel".into(),
        "1af4" => "Virtio".into(),
        "15ad" => "VMware".into(),
        "80ee" => "VirtualBox".into(),
        "1234" => "QEMU".into(),
        "1b36" => "Red Hat".into(),
        "1414" => "Microsoft".into(),
        "1a03" => "ASPEED".into(),
        "102b" => "Matrox".into(),
        "5143" => "Qualcomm".into(),
        "1ed5" => "Moore Threads".into(),
        _ => vendor_name.and_then(|n| n.split_whitespace().next()).unwrap_or("").to_string(),
    }
}

// Turn a pci.ids device name into a product name:
// "AD106M [GeForce RTX 4070 Max-Q / Mobile]" -> "GeForce RTX 4070 Mobile"
// "Navi 31 [Radeon RX 7900 XT/7900 XTX/7900 GRE/7900M]" -> "Radeon RX 7900 XT"
pub fn product_name(device: &str) -> String {
    let inner = match (device.find('['), device.rfind(']')) {
        (Some(a), Some(b)) if b > a => &device[a + 1..b],
        _ => device,
    };
    let mut alternatives = inner.split(" / ").map(str::trim);
    let first = alternatives.next().unwrap_or(inner);
    let mobile = alternatives.any(|a| a == "Mobile");
    // Unspaced "/" separates sibling models of the same chip: keep the first
    let first = first.split('/').next().unwrap_or(first);
    let mut name: Vec<&str> = first.split_whitespace().filter(|w| !matches!(*w, "Max-Q" | "Max-P")).collect();
    if mobile {
        name.push("Mobile");
    }
    name.join(" ")
}

// ---- classification ----

const AMD_APU_MARKERS: &[&str] = &[
    "Strix",
    "Krackan",
    "Phoenix",
    "Hawk Point",
    "Rembrandt",
    "Barcelo",
    "Cezanne",
    "Lucienne",
    "Renoir",
    "Picasso",
    "Raven",
    "Dali",
    "Pollock",
    "Mendocino",
    "Van Gogh",
    "Granite Ridge",
    "Raphael",
    "Stoney",
    "Carrizo",
    "Kaveri",
    "Kabini",
    "Mullins",
    "Radeon Graphics",
    "Radeon Vega Mobile",
    "Radeon 610M",
    "Radeon 660M",
    "Radeon 680M",
    "Radeon 740M",
    "Radeon 760M",
    "Radeon 780M",
    "Radeon 880M",
    "Radeon 890M",
    "Radeon 8060S",
    "Radeon 8050S",
];

struct Card {
    vendor_id: String,
    slot: String,
    name: String,
}

fn is_integrated(card: &Card, device_name: &str, cpu_has_amd_igpu: bool) -> bool {
    match card.vendor_id.as_str() {
        "10de" => false,
        // Intel integrated graphics always sit at PCI 00:02.0
        "8086" => card.slot.ends_with("00:02.0"),
        "1002" => cpu_has_amd_igpu || AMD_APU_MARKERS.iter().any(|m| device_name.contains(m)),
        // Server BMCs and virtual GPUs
        _ => true,
    }
}

fn cpu_has_amd_igpu() -> bool {
    use std::io::Read;
    let mut buf = [0u8; 4096];
    let n = fs::File::open("/proc/cpuinfo").and_then(|mut f| f.read(&mut buf)).unwrap_or(0);
    let head = &buf[..n];
    memmem::find(head, b"AMD").is_some() && memmem::find(head, b"Radeon").is_some()
}

// Name for GPUs that aren't on PCI (ARM SoCs), from the kernel driver
fn platform_gpu_name(device: &Path) -> Option<String> {
    let driver = fs::read_link(device.join("driver")).ok()?;
    let driver = driver.file_name()?.to_str()?;
    Some(
        match driver {
            "asahi" => "Apple GPU",
            "v3d" | "vc4" => "Broadcom VideoCore",
            "panfrost" | "panthor" | "lima" => "Arm Mali",
            "msm" | "msm_dpu" => "Qualcomm Adreno",
            "etnaviv" => "Vivante GPU",
            "pvrsrvkm" | "powervr" => "PowerVR",
            "tegra" | "nouveau" => "NVIDIA Tegra",
            other => other,
        }
        .to_string(),
    )
}

fn detect() -> GpuInfo {
    let mut info = GpuInfo::default();
    let Ok(entries) = fs::read_dir("/sys/class/drm") else { return info };
    let db = pci_ids();
    let amd_apu = cpu_has_amd_igpu();
    let mut seen = std::collections::HashSet::new();

    let mut names: Vec<_> = entries.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    for name in names {
        // cardN only (not cardN-HDMI-A-1 connectors or renderD nodes)
        if !name.strip_prefix("card").is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())) {
            continue;
        }
        let device = Path::new("/sys/class/drm").join(&name).join("device");
        // Several cards (e.g. simpledrm + real driver) can share one device
        let Ok(real) = fs::canonicalize(&device) else { continue };
        if !seen.insert(real.clone()) {
            continue;
        }

        let uevent = fs::read_to_string(device.join("uevent")).unwrap_or_default();
        let field = |k: &str| uevent.lines().find_map(|l| l.strip_prefix(k)).map(str::to_string);

        let Some(pci_id) = field("PCI_ID=") else {
            // Non-PCI GPU; skip framebuffer-only devices like simpledrm/efifb
            if let Some(n) = platform_gpu_name(&device)
                .filter(|n| !matches!(n.as_str(), "simple-framebuffer" | "simpledrm" | "efi-framebuffer"))
            {
                info.integrated.push(n);
            }
            continue;
        };
        let Some((vendor_id, device_id)) =
            pci_id.to_ascii_lowercase().split_once(':').map(|(v, d)| (v.to_string(), d.to_string()))
        else {
            continue;
        };
        let slot = field("PCI_SLOT_NAME=").unwrap_or_default();

        let (vendor_name, device_name) =
            db.as_deref().map(|db| pci_lookup(db, &vendor_id, &device_id)).unwrap_or((None, None));
        let device_name = device_name.unwrap_or_else(|| format!("Device {device_id}"));
        let vendor = vendor_short(&vendor_id, vendor_name.as_deref());
        let product = product_name(&device_name);
        let full =
            if vendor.is_empty() || product.starts_with(&vendor) { product } else { format!("{vendor} {product}") };

        let card = Card { vendor_id, slot, name: full };
        if is_integrated(&card, &device_name, amd_apu) {
            info.integrated.push(card.name);
        } else {
            info.discrete.push(card.name);
        }
    }
    info
}

fn encode(info: &GpuInfo) -> String {
    let mut s = String::new();
    for g in &info.integrated {
        s.push_str("i:");
        s.push_str(g);
        s.push('\n');
    }
    for g in &info.discrete {
        s.push_str("d:");
        s.push_str(g);
        s.push('\n');
    }
    s
}

fn decode(s: &str) -> GpuInfo {
    let mut info = GpuInfo::default();
    for line in s.lines() {
        if let Some(g) = line.strip_prefix("i:") {
            info.integrated.push(g.to_string());
        } else if let Some(g) = line.strip_prefix("d:") {
            info.discrete.push(g.to_string());
        }
    }
    info
}

// All GPUs, cached per boot (drivers and hardware can only change across reboots)
pub fn gpu() -> GpuInfo {
    cache::get_or_compute("gpu", cache::boot_id(), || {
        let info = detect();
        (!info.integrated.is_empty() || !info.discrete.is_empty()).then(|| encode(&info))
    })
    .map(|s| decode(&s))
    .unwrap_or_default()
}

// Collapse identical GPUs: ["A", "A", "B"] -> ["2x A", "B"]
fn grouped(names: &[String]) -> Vec<String> {
    let mut out: Vec<(usize, &String)> = Vec::new();
    for n in names {
        match out.iter_mut().find(|(_, m)| *m == n) {
            Some((c, _)) => *c += 1,
            None => out.push((1, n)),
        }
    }
    out.into_iter().map(|(c, n)| if c > 1 { format!("{c}x {n}") } else { n.clone() }).collect()
}

// Rows for the GPU entry according to the display mode
pub fn format_gpu_display(info: &GpuInfo, mode: GpuDisplayMode) -> Vec<(String, String)> {
    let list: Vec<String> = match mode {
        GpuDisplayMode::Auto if !info.discrete.is_empty() => grouped(&info.discrete),
        GpuDisplayMode::Auto => grouped(&info.integrated),
        GpuDisplayMode::Integrated => grouped(&info.integrated),
        GpuDisplayMode::Discrete => grouped(&info.discrete),
        GpuDisplayMode::Both => grouped(&info.discrete).into_iter().chain(grouped(&info.integrated)).collect(),
    };
    match list.len() {
        0 => vec![],
        1 => vec![("GPU".into(), list.into_iter().next().unwrap_or_default())],
        n => {
            let mut rows = vec![("GPUs".to_string(), String::new())];
            rows.extend(
                list.into_iter().enumerate().map(|(i, g)| ((if i + 1 == n { "╰─" } else { "├─" }).to_string(), g)),
            );
            rows
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DB: &[u8] = b"# comment\n1002  Advanced Micro Devices, Inc. [AMD/ATI]\n\t744c  Navi 31 [Radeon RX 7900 XT/7900 XTX/7900 GRE/7900M]\n\t\t1002 0e3b  sub\n10de  NVIDIA Corporation\n\t2860  AD106M [GeForce RTX 4070 Max-Q / Mobile]\n8086  Intel Corporation\n\t7d55  Meteor Lake-P [Intel Arc Graphics]\n\t2860  not nvidia\n";

    #[test]
    fn lookup() {
        let (v, d) = pci_lookup(DB, "10de", "2860");
        assert_eq!(v.as_deref(), Some("NVIDIA Corporation"));
        assert_eq!(d.as_deref(), Some("AD106M [GeForce RTX 4070 Max-Q / Mobile]"));
        assert_eq!(pci_lookup(DB, "8086", "2860").1.as_deref(), Some("not nvidia"));
        assert_eq!(pci_lookup(DB, "1002", "2860").1, None);
        assert_eq!(pci_lookup(DB, "dead", "beef"), (None, None));
    }

    #[test]
    fn products() {
        assert_eq!(product_name("AD106M [GeForce RTX 4070 Max-Q / Mobile]"), "GeForce RTX 4070 Mobile");
        assert_eq!(product_name("Navi 31 [Radeon RX 7900 XT/7900 XTX/7900 GRE/7900M]"), "Radeon RX 7900 XT");
        assert_eq!(product_name("Meteor Lake-P [Intel Arc Graphics]"), "Intel Arc Graphics");
        assert_eq!(
            product_name("Core Ultra 200V Series Processors Arc Graphics 130V/140V GPU"),
            "Core Ultra 200V Series Processors Arc Graphics 130V"
        );
    }

    #[test]
    fn classification() {
        let intel = |slot: &str| Card { vendor_id: "8086".into(), slot: slot.into(), name: String::new() };
        assert!(is_integrated(&intel("0000:00:02.0"), "Meteor Lake-P [Intel Arc Graphics]", false));
        assert!(!is_integrated(&intel("0000:03:00.0"), "DG2 [Arc A770]", false));
        let amd = Card { vendor_id: "1002".into(), slot: "0000:03:00.0".into(), name: String::new() };
        assert!(!is_integrated(&amd, "Navi 31 [Radeon RX 7900 XT]", false));
        assert!(is_integrated(&amd, "Phoenix1", false));
    }

    #[test]
    fn display_modes() {
        let info =
            GpuInfo { integrated: vec!["Intel UHD".into()], discrete: vec!["NVIDIA A".into(), "NVIDIA A".into()] };
        assert_eq!(format_gpu_display(&info, GpuDisplayMode::Auto), vec![("GPU".into(), "2x NVIDIA A".into())]);
        assert_eq!(format_gpu_display(&info, GpuDisplayMode::Both).len(), 3);
        assert!(format_gpu_display(&GpuInfo::default(), GpuDisplayMode::Discrete).is_empty());
        assert_eq!(decode(&encode(&info)), info);
    }
}
