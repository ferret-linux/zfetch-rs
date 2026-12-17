use std::fs;
use std::fs::File;
use std::os::unix::io::AsRawFd;

use super::{format_display_str, format_screens};

// DRM ioctl structures for getting connector mode info and rotation
#[repr(C)]
struct DrmModeGetConnector {
    encoders_ptr: u64,
    modes_ptr: u64,
    props_ptr: u64,
    prop_values_ptr: u64,
    count_modes: u32,
    count_props: u32,
    count_encoders: u32,
    encoder_id: u32,
    connector_id: u32,
    connector_type: u32,
    connector_type_id: u32,
    connection: u32,
    mm_width: u32,
    mm_height: u32,
    subpixel: u32,
    _pad: u32,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct DrmModeModeinfo {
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
    type_: u32,
    name: [u8; 32],
}

#[repr(C)]
struct DrmModeGetEncoder {
    encoder_id: u32,
    encoder_type: u32,
    crtc_id: u32,
    possible_crtcs: u32,
    possible_clones: u32,
}

#[repr(C)]
struct DrmModeGetCrtc {
    set_connectors_ptr: u64,
    count_connectors: u32,
    crtc_id: u32,
    fb_id: u32,
    x: u32,
    y: u32,
    gamma_size: u32,
    mode_valid: u32,
    mode: DrmModeModeinfo,
}

#[repr(C)]
struct DrmModeGetPlaneRes {
    plane_id_ptr: u64,
    count_planes: u32,
}

#[repr(C)]
struct DrmModeGetPlane {
    plane_id: u32,
    crtc_id: u32,
    fb_id: u32,
    possible_crtcs: u32,
    gamma_size: u32,
    count_format_types: u32,
    format_type_ptr: u64,
}

#[repr(C)]
struct DrmModeObjGetProperties {
    props_ptr: u64,
    prop_values_ptr: u64,
    count_props: u32,
    obj_id: u32,
    obj_type: u32,
}

#[repr(C)]
struct DrmModeGetProperty {
    values_ptr: u64,
    enum_blob_ptr: u64,
    prop_id: u32,
    flags: u32,
    name: [u8; 32],
    count_values: u32,
    count_enum_blobs: u32,
}

// DRM ioctl numbers: _IOWR('d', nr, T) / _IOW('d', nr, T). The encoding differs per architecture.
#[cfg(any(
    target_arch = "powerpc",
    target_arch = "powerpc64",
    target_arch = "mips",
    target_arch = "mips64",
    target_arch = "sparc64"
))]
const fn ioc(write_only: bool, nr: u32, size: usize) -> libc::Ioctl {
    // dir: 3 bits at 29 (READ=2, WRITE=4); size: 13 bits
    let dir: u32 = if write_only { 4 } else { 6 };
    ((dir << 29) | ((size as u32 & 0x1fff) << 16) | ((b'd' as u32) << 8) | nr) as libc::Ioctl
}

#[cfg(not(any(
    target_arch = "powerpc",
    target_arch = "powerpc64",
    target_arch = "mips",
    target_arch = "mips64",
    target_arch = "sparc64"
)))]
const fn ioc(write_only: bool, nr: u32, size: usize) -> libc::Ioctl {
    // dir: 2 bits at 30 (WRITE=1, READ=2); size: 14 bits
    let dir: u32 = if write_only { 1 } else { 3 };
    ((dir << 30) | ((size as u32 & 0x3fff) << 16) | ((b'd' as u32) << 8) | nr) as libc::Ioctl
}

const DRM_IOCTL_SET_CLIENT_CAP: libc::Ioctl = ioc(true, 0x0d, 16);
const DRM_IOCTL_MODE_GETCRTC: libc::Ioctl = ioc(false, 0xa1, std::mem::size_of::<DrmModeGetCrtc>());
const DRM_IOCTL_MODE_GETENCODER: libc::Ioctl = ioc(false, 0xa6, std::mem::size_of::<DrmModeGetEncoder>());
const DRM_IOCTL_MODE_GETCONNECTOR: libc::Ioctl = ioc(false, 0xa7, std::mem::size_of::<DrmModeGetConnector>());
const DRM_IOCTL_MODE_GETPROPERTY: libc::Ioctl = ioc(false, 0xaa, std::mem::size_of::<DrmModeGetProperty>());
const DRM_IOCTL_MODE_GETPLANERESOURCES: libc::Ioctl = ioc(false, 0xb5, std::mem::size_of::<DrmModeGetPlaneRes>());
const DRM_IOCTL_MODE_GETPLANE: libc::Ioctl = ioc(false, 0xb6, std::mem::size_of::<DrmModeGetPlane>());
const DRM_IOCTL_MODE_OBJ_GETPROPERTIES: libc::Ioctl = ioc(false, 0xb9, std::mem::size_of::<DrmModeObjGetProperties>());

// The values the kernel headers give on x86_64 (guards the struct layouts above)
#[cfg(target_arch = "x86_64")]
const _: () = {
    assert!(DRM_IOCTL_MODE_GETCONNECTOR as u32 == 0xc05064a7);
    assert!(DRM_IOCTL_MODE_GETENCODER as u32 == 0xc01464a6);
    assert!(DRM_IOCTL_MODE_GETCRTC as u32 == 0xc06864a1);
    assert!(DRM_IOCTL_MODE_GETPLANERESOURCES as u32 == 0xc01064b5);
    assert!(DRM_IOCTL_MODE_GETPLANE as u32 == 0xc02064b6);
    assert!(DRM_IOCTL_MODE_OBJ_GETPROPERTIES as u32 == 0xc02064b9);
    assert!(DRM_IOCTL_MODE_GETPROPERTY as u32 == 0xc04064aa);
    assert!(DRM_IOCTL_SET_CLIENT_CAP as u32 == 0x4010640d);
};

// DRM object types
const DRM_MODE_OBJECT_PLANE: u32 = 0xeeeeeeee;

// DRM rotation values (bitmask)
const DRM_MODE_ROTATE_0: u64 = 1 << 0;
const DRM_MODE_ROTATE_90: u64 = 1 << 1;
const DRM_MODE_ROTATE_270: u64 = 1 << 3;

// Get rotation for a CRTC by checking its primary plane's rotation property
fn get_crtc_rotation(fd: i32, crtc_id: u32, plane_ids: &[u32]) -> u64 {
    if plane_ids.is_empty() {
        return DRM_MODE_ROTATE_0;
    }

    // Find the plane associated with this CRTC
    for &plane_id in plane_ids {
        let mut plane = DrmModeGetPlane {
            plane_id,
            crtc_id: 0,
            fb_id: 0,
            possible_crtcs: 0,
            gamma_size: 0,
            count_format_types: 0,
            format_type_ptr: 0,
        };

        if unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_GETPLANE, &mut plane) } < 0 {
            continue;
        }

        // Check if this plane is attached to our CRTC
        if plane.crtc_id != crtc_id {
            continue;
        }

        // Get plane properties to find rotation
        let mut obj_props = DrmModeObjGetProperties {
            props_ptr: 0,
            prop_values_ptr: 0,
            count_props: 0,
            obj_id: plane_id,
            obj_type: DRM_MODE_OBJECT_PLANE,
        };

        if unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_OBJ_GETPROPERTIES, &mut obj_props) } < 0 {
            continue;
        }

        if obj_props.count_props == 0 {
            continue;
        }

        let mut props: Vec<u32> = vec![0; obj_props.count_props as usize];
        let mut prop_values: Vec<u64> = vec![0; obj_props.count_props as usize];
        obj_props.props_ptr = props.as_mut_ptr() as u64;
        obj_props.prop_values_ptr = prop_values.as_mut_ptr() as u64;

        if unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_OBJ_GETPROPERTIES, &mut obj_props) } < 0 {
            continue;
        }

        // Look for "rotation" property
        for i in 0..obj_props.count_props as usize {
            let mut prop = DrmModeGetProperty {
                values_ptr: 0,
                enum_blob_ptr: 0,
                prop_id: props[i],
                flags: 0,
                name: [0; 32],
                count_values: 0,
                count_enum_blobs: 0,
            };

            if unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_GETPROPERTY, &mut prop) } < 0 {
                continue;
            }

            let name = std::str::from_utf8(&prop.name).unwrap_or("").trim_end_matches('\0');

            if name == "rotation" {
                return prop_values[i];
            }
        }
    }

    DRM_MODE_ROTATE_0
}

// Plane IDs of a card (needed to look up rotation)
fn plane_ids(fd: i32) -> Vec<u32> {
    let mut res = DrmModeGetPlaneRes { plane_id_ptr: 0, count_planes: 0 };
    if unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_GETPLANERESOURCES, &mut res) } < 0 || res.count_planes == 0 {
        return Vec::new();
    }
    let mut ids = vec![0u32; res.count_planes as usize];
    res.plane_id_ptr = ids.as_mut_ptr() as u64;
    if unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_GETPLANERESOURCES, &mut res) } < 0 {
        return Vec::new();
    }
    ids.truncate(res.count_planes as usize);
    ids
}

// Active mode of a connector: (mode, crtc id), or None if the output is off
fn active_mode(fd: i32, connector_id: u32) -> Option<(DrmModeModeinfo, u32)> {
    let mut conn: DrmModeGetConnector = unsafe { std::mem::zeroed() };
    conn.connector_id = connector_id;
    // With all counts zero the kernel only fills in the scalar fields (incl. encoder_id)
    if unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_GETCONNECTOR, &mut conn) } < 0 || conn.encoder_id == 0 {
        return None;
    }
    let mut encoder = DrmModeGetEncoder {
        encoder_id: conn.encoder_id,
        encoder_type: 0,
        crtc_id: 0,
        possible_crtcs: 0,
        possible_clones: 0,
    };
    if unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_GETENCODER, &mut encoder) } < 0 || encoder.crtc_id == 0 {
        return None;
    }
    let mut crtc: DrmModeGetCrtc = unsafe { std::mem::zeroed() };
    crtc.crtc_id = encoder.crtc_id;
    if unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_GETCRTC, &mut crtc) } < 0 || crtc.mode_valid == 0 {
        return None;
    }
    Some((crtc.mode, encoder.crtc_id))
}

// Exact refresh rate from the mode timings, rounded to the nearest Hz
fn refresh_hz(mode: &DrmModeModeinfo) -> u64 {
    const INTERLACE: u32 = 1 << 4;
    const DBLSCAN: u32 = 1 << 5;
    let (htotal, vtotal) = (mode.htotal as u64, mode.vtotal as u64);
    if htotal == 0 || vtotal == 0 {
        return mode.vrefresh as u64;
    }
    let mut num = mode.clock as u64 * 1000;
    let mut den = htotal * vtotal;
    if mode.flags & INTERLACE != 0 {
        num *= 2;
    }
    if mode.flags & DBLSCAN != 0 {
        den *= 2;
    }
    if mode.vscan > 1 {
        den *= mode.vscan as u64;
    }
    (num + den / 2) / den
}

// Get screen info using DRM ioctls on every card - no subprocess needed.
// Hybrid laptops drive outputs from both GPUs (e.g. eDP on the iGPU, HDMI on the dGPU).
pub fn screen_from_drm() -> Option<Vec<(String, String)>> {
    let mut screens: Vec<(bool, String)> = Vec::new();
    let mut cards: std::collections::BTreeMap<String, Vec<(String, u32)>> = Default::default();

    for entry in fs::read_dir("/sys/class/drm").ok()?.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some((card, connector)) = name.split_once('-') else { continue };
        if !card.starts_with("card") || connector.starts_with("Writeback") {
            continue;
        }
        let path = entry.path();
        if fs::read_to_string(path.join("status")).map(|s| s.trim() != "connected").unwrap_or(true) {
            continue;
        }
        let Some(id) = fs::read_to_string(path.join("connector_id")).ok().and_then(|s| s.trim().parse().ok()) else {
            continue;
        };
        cards.entry(card.to_string()).or_default().push((connector.to_string(), id));
    }

    for (card, connectors) in &cards {
        let Ok(file) = File::open(format!("/dev/dri/{card}")) else { continue };
        let fd = file.as_raw_fd();
        // Universal planes are needed to read the rotation property
        let cap: [u64; 2] = [2, 1];
        unsafe { libc::ioctl(fd, DRM_IOCTL_SET_CLIENT_CAP, cap.as_ptr()) };
        let planes = plane_ids(fd);

        for (connector, id) in connectors {
            let Some((mode, crtc_id)) = active_mode(fd, *id) else { continue };
            let rotation = get_crtc_rotation(fd, crtc_id, &planes);
            let is_portrait =
                (rotation & (DRM_MODE_ROTATE_90 | DRM_MODE_ROTATE_270)) != 0 || mode.vdisplay > mode.hdisplay;
            let res = format!("{}x{}", mode.hdisplay, mode.vdisplay);
            let is_primary =
                connector.starts_with("eDP") || connector.starts_with("LVDS") || connector.starts_with("DSI");
            screens.push((is_primary, format_display_str(is_portrait, &res, refresh_hz(&mode))));
        }
    }

    (!screens.is_empty()).then(|| format_screens(screens))
}
