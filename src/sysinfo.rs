use alloc::string::String;
use alloc::vec::Vec;
use core::ffi::c_void;
use core::ptr;

use crate::fs;
use crate::util;
use crate::win::*;

pub struct GpuInfo {
    pub name: String,
    pub vram_mb: u64,
}

pub struct PhysDiskInfo {
    pub index: u32,
    pub model: String,
    pub kind: &'static str, // "SSD" or "HDD"
    pub bus: &'static str,  // "NVMe", "SATA", "USB", etc.
    pub size_bytes: u64,
}

pub struct VolumeInfo {
    pub root: String,
    pub label: String,
    pub free_bytes: u64,
    pub total_bytes: u64,
}

pub struct NetAdapterInfo {
    pub alias: String,
    pub desc: String,
    pub link_mbps: u64,
    pub in_bytes: u64,
    pub out_bytes: u64,
    pub rx_bps: u64,
    pub tx_bps: u64,
}

pub struct SystemSnapshot {
    pub os: String,
    pub host: String,
    pub user: String,
    pub uptime: String,
    pub cpu_name: String,
    pub cpu_cores: u32,
    pub cpu_pct: Option<u8>,
    pub ram_total: u64,
    pub ram_used: u64,
    pub ram_free: u64,
    pub ram_pct: u32,
    pub gpus: Vec<GpuInfo>,
    pub phys_disks: Vec<PhysDiskInfo>,
    pub ssd_count: u32,
    pub hdd_count: u32,
    pub volumes: Vec<VolumeInfo>,
    pub nets: Vec<NetAdapterInfo>,
    pub prev_cpu: (u64, u64, u64),
    pub last_net_tick: u64,
}

#[inline]
fn ft_to_u64(ft: FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
}

fn read_cpu_times() -> (u64, u64, u64) {
    let mut idle = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    if unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) } != 0 {
        (ft_to_u64(idle), ft_to_u64(kernel), ft_to_u64(user))
    } else {
        (0, 0, 0)
    }
}

impl SystemSnapshot {
    pub fn collect_initial() -> Self {
        let mut osv = OSVERSIONINFOW::default();
        osv.dwOSVersionInfoSize = core::mem::size_of::<OSVERSIONINFOW>() as DWORD;
        unsafe {
            RtlGetVersion(&mut osv);
        }
        let mut os = String::from(if osv.dwMajorVersion >= 10 && osv.dwBuildNumber >= 22000 {
            "Windows 11"
        } else if osv.dwMajorVersion >= 10 {
            "Windows 10"
        } else {
            "Windows"
        });
        os.push_str(" (Build ");
        os.push_str(&util::fmt_u64(osv.dwBuildNumber as u64));
        os.push(')');

        let host = computer_name();
        let user = get_env("USERNAME").unwrap_or_else(|| String::from("user"));

        let mut si = SYSTEM_INFO::default();
        unsafe {
            GetSystemInfo(&mut si);
        }
        let cpu_name = cpu_brand_string();
        let cpu_cores = si.dwNumberOfProcessors;

        let gpus = query_gpus();
        let (phys_disks, ssd_count, hdd_count) = query_physical_disks();
        let volumes = query_volumes();
        let nets = query_networks();
        let prev_cpu = read_cpu_times();
        let last_net_tick = unsafe { GetTickCount64() };

        let mut snap = Self {
            os,
            host,
            user,
            uptime: String::new(),
            cpu_name,
            cpu_cores,
            cpu_pct: None,
            ram_total: 0,
            ram_used: 0,
            ram_free: 0,
            ram_pct: 0,
            gpus,
            phys_disks,
            ssd_count,
            hdd_count,
            volumes,
            nets,
            prev_cpu,
            last_net_tick,
        };
        snap.refresh_dynamic_fields(false);
        snap
    }

    pub fn refresh_live(&mut self) {
        self.refresh_dynamic_fields(true);
    }

    fn refresh_dynamic_fields(&mut self, compute_deltas: bool) {
        // Uptime
        let now_tick = unsafe { GetTickCount64() };
        let secs = now_tick / 1000;
        let days = secs / 86400;
        let hours = (secs % 86400) / 3600;
        let mins = (secs % 3600) / 60;
        let mut up = String::new();
        if days > 0 {
            up.push_str(&util::fmt_u64(days));
            up.push_str("d ");
        }
        up.push_str(&util::fmt_u64(hours));
        up.push_str("h ");
        up.push_str(&util::fmt_u64(mins));
        up.push('m');
        self.uptime = up;

        // RAM
        let mut ms = MEMORYSTATUSEX::default();
        ms.dwLength = core::mem::size_of::<MEMORYSTATUSEX>() as DWORD;
        if unsafe { GlobalMemoryStatusEx(&mut ms) } != 0 {
            self.ram_total = ms.ullTotalPhys;
            self.ram_free = ms.ullAvailPhys;
            self.ram_used = ms.ullTotalPhys.saturating_sub(ms.ullAvailPhys);
            self.ram_pct = ms.dwMemoryLoad;
        }

        // CPU %
        if compute_deltas {
            let cur_cpu = read_cpu_times();
            let d_idle = cur_cpu.0.saturating_sub(self.prev_cpu.0);
            let d_kern = cur_cpu.1.saturating_sub(self.prev_cpu.1);
            let d_user = cur_cpu.2.saturating_sub(self.prev_cpu.2);
            let total = d_kern + d_user;
            if total > 0 {
                let busy = total.saturating_sub(d_idle);
                self.cpu_pct = Some(((busy * 100) / total).min(100) as u8);
            }
            self.prev_cpu = cur_cpu;

            // Network live bandwidth
            let dt_ms = now_tick.saturating_sub(self.last_net_tick).max(1);
            let mut new_nets = query_networks();
            for nn in &mut new_nets {
                if let Some(old) = self.nets.iter().find(|o| o.alias == nn.alias && o.desc == nn.desc)
                {
                    let d_in = nn.in_bytes.saturating_sub(old.in_bytes);
                    let d_out = nn.out_bytes.saturating_sub(old.out_bytes);
                    nn.rx_bps = (d_in * 1000) / dt_ms;
                    nn.tx_bps = (d_out * 1000) / dt_ms;
                }
            }
            self.nets = new_nets;
            self.last_net_tick = now_tick;
        }
    }
}

fn query_volumes() -> Vec<VolumeInfo> {
    let mut out = Vec::new();
    for d in fs::list_drives() {
        if let Some((free, total)) = fs::disk_space(&d.root) {
            if total > 0 {
                out.push(VolumeInfo {
                    root: d.root,
                    label: d.label,
                    free_bytes: free,
                    total_bytes: total,
                });
            }
        }
    }
    out
}

fn query_physical_disks() -> (Vec<PhysDiskInfo>, u32, u32) {
    const IOCTL_STORAGE_QUERY_PROPERTY: DWORD = 0x002D_1400;
    const IOCTL_DISK_GET_DRIVE_GEOMETRY_EX: DWORD = 0x0007_00A0;

    let mut disks = Vec::new();
    let mut ssd_count = 0u32;
    let mut hdd_count = 0u32;

    for idx in 0..16u32 {
        let mut path = String::from("\\\\.\\PhysicalDrive");
        path.push_str(&util::fmt_u64(idx as u64));
        let wp = to_wide(&path);
        let h = unsafe {
            CreateFileW(
                wp.as_ptr(),
                0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                ptr::null_mut(),
                OPEN_EXISTING,
                0,
                ptr::null_mut(),
            )
        };
        if h == INVALID_HANDLE_VALUE {
            continue;
        }

        // 1. Model & BusType via StorageDeviceProperty (PropertyId = 0)
        let mut query = [0u8; 12];
        query[0] = 0; // PropertyId = StorageDeviceProperty
        query[4] = 0; // QueryType = PropertyStandardQuery
        let mut desc_buf = [0u8; 512];
        let mut ret = 0u32;
        let mut model = String::new();
        let mut bus = "Disk";
        if unsafe {
            DeviceIoControl(
                h,
                IOCTL_STORAGE_QUERY_PROPERTY,
                query.as_ptr() as *const c_void,
                query.len() as DWORD,
                desc_buf.as_mut_ptr() as *mut c_void,
                desc_buf.len() as DWORD,
                &mut ret,
                ptr::null_mut(),
            )
        } != 0
            && ret >= 32
        {
            let prod_off = u32::from_le_bytes([desc_buf[16], desc_buf[17], desc_buf[18], desc_buf[19]]) as usize;
            let bus_type = u32::from_le_bytes([desc_buf[28], desc_buf[29], desc_buf[30], desc_buf[31]]);
            bus = match bus_type {
                17 => "NVMe",
                11 => "SATA",
                7 => "USB",
                3 => "ATA",
                8 => "RAID",
                10 => "SAS",
                _ => "Disk",
            };
            if prod_off > 0 && prod_off < ret as usize {
                let end = desc_buf[prod_off..ret as usize]
                    .iter()
                    .position(|&b| b == 0)
                    .map(|p| prod_off + p)
                    .unwrap_or(ret as usize);
                if let Ok(s) = core::str::from_utf8(&desc_buf[prod_off..end]) {
                    model = String::from(s.trim());
                }
            }
        }
        if model.is_empty() {
            model = String::from("PhysicalDrive");
            model.push_str(&util::fmt_u64(idx as u64));
        }

        // 2. Seek penalty (SSD vs HDD) via StorageDeviceSeekPenaltyProperty (PropertyId = 7)
        query[0] = 7;
        let mut sp_buf = [0u8; 16];
        let mut is_ssd = bus == "NVMe";
        if unsafe {
            DeviceIoControl(
                h,
                IOCTL_STORAGE_QUERY_PROPERTY,
                query.as_ptr() as *const c_void,
                query.len() as DWORD,
                sp_buf.as_mut_ptr() as *mut c_void,
                sp_buf.len() as DWORD,
                &mut ret,
                ptr::null_mut(),
            )
        } != 0
            && ret >= 12
        {
            is_ssd = sp_buf[8] == 0;
        }

        // 3. Total size via IOCTL_DISK_GET_DRIVE_GEOMETRY_EX (DiskSize at offset 24)
        let mut geo_buf = [0u8; 64];
        let mut size_bytes = 0u64;
        if unsafe {
            DeviceIoControl(
                h,
                IOCTL_DISK_GET_DRIVE_GEOMETRY_EX,
                ptr::null(),
                0,
                geo_buf.as_mut_ptr() as *mut c_void,
                geo_buf.len() as DWORD,
                &mut ret,
                ptr::null_mut(),
            )
        } != 0
            && ret >= 32
        {
            let sz = i64::from_le_bytes([
                geo_buf[24], geo_buf[25], geo_buf[26], geo_buf[27], geo_buf[28], geo_buf[29],
                geo_buf[30], geo_buf[31],
            ]);
            size_bytes = sz.max(0) as u64;
        }

        unsafe {
            CloseHandle(h);
        }

        let kind = if is_ssd {
            ssd_count += 1;
            "SSD"
        } else {
            hdd_count += 1;
            "HDD"
        };
        disks.push(PhysDiskInfo {
            index: idx,
            model,
            kind,
            bus,
            size_bytes,
        });
    }

    (disks, ssd_count, hdd_count)
}

fn query_gpus() -> Vec<GpuInfo> {
    #[repr(C)]
    struct Guid {
        d1: u32,
        d2: u16,
        d3: u16,
        d4: [u8; 8],
    }
    const IID_IDXGIFACTORY1: Guid = Guid {
        d1: 0x770a_ae78,
        d2: 0xf26f,
        d3: 0x4dba,
        d4: [0xa8, 0x29, 0x25, 0x3c, 0x83, 0xd1, 0xb3, 0x87],
    };

    let mut out = Vec::new();
    let hmod = unsafe { LoadLibraryA(b"dxgi.dll\0".as_ptr()) };
    if hmod.is_null() {
        return out;
    }
    let proc = unsafe { GetProcAddress(hmod, b"CreateDXGIFactory1\0".as_ptr()) };
    if proc.is_null() {
        unsafe { FreeLibrary(hmod) };
        return out;
    }
    type CreateFactory1Fn =
        unsafe extern "system" fn(riid: *const Guid, pp_factory: *mut *mut c_void) -> i32;
    let create_factory: CreateFactory1Fn = unsafe { core::mem::transmute(proc) };

    let mut factory: *mut c_void = ptr::null_mut();
    if unsafe { create_factory(&IID_IDXGIFACTORY1, &mut factory) } < 0 || factory.is_null() {
        unsafe { FreeLibrary(hmod) };
        return out;
    }

    unsafe {
        let f_vt = *(factory as *const *const *const c_void);
        type EnumAdapters1Fn = unsafe extern "system" fn(
            this: *mut c_void,
            adapter: u32,
            pp_adapter: *mut *mut c_void,
        ) -> i32;
        type ReleaseFn = unsafe extern "system" fn(this: *mut c_void) -> u32;
        let enum_adapters1: EnumAdapters1Fn = core::mem::transmute(*f_vt.add(12));
        let release_factory: ReleaseFn = core::mem::transmute(*f_vt.add(2));

        let mut idx = 0u32;
        loop {
            let mut adapter: *mut c_void = ptr::null_mut();
            if enum_adapters1(factory, idx, &mut adapter) < 0 || adapter.is_null() {
                break;
            }
            let a_vt = *(adapter as *const *const *const c_void);
            type GetDesc1Fn = unsafe extern "system" fn(this: *mut c_void, p_desc: *mut u8) -> i32;
            let get_desc1: GetDesc1Fn = core::mem::transmute(*a_vt.add(10));
            let release_adapter: ReleaseFn = core::mem::transmute(*a_vt.add(2));

            let mut desc = [0u8; 312];
            if get_desc1(adapter, desc.as_mut_ptr()) >= 0 {
                // Flags at offset 304: bit 1 (2) = DXGI_ADAPTER_FLAG_SOFTWARE
                let flags = u32::from_le_bytes([desc[304], desc[305], desc[306], desc[307]]);
                if (flags & 2) == 0 {
                    let mut wname = [0u16; 128];
                    for k in 0..128 {
                        wname[k] = u16::from_le_bytes([desc[k * 2], desc[k * 2 + 1]]);
                    }
                    let name = from_wide_slice(&wname);
                    let vram_bytes = usize::from_le_bytes([
                        desc[272], desc[273], desc[274], desc[275], desc[276], desc[277], desc[278],
                        desc[279],
                    ]) as u64;
                    out.push(GpuInfo {
                        name,
                        vram_mb: vram_bytes / (1024 * 1024),
                    });
                }
            }
            release_adapter(adapter);
            idx += 1;
        }
        release_factory(factory);
        FreeLibrary(hmod);
    }
    out
}

fn query_networks() -> Vec<NetAdapterInfo> {
    let mut out = Vec::new();
    let hmod = unsafe { LoadLibraryA(b"iphlpapi.dll\0".as_ptr()) };
    if hmod.is_null() {
        return out;
    }
    let p_get = unsafe { GetProcAddress(hmod, b"GetIfTable2\0".as_ptr()) };
    let p_free = unsafe { GetProcAddress(hmod, b"FreeMibTable\0".as_ptr()) };
    if p_get.is_null() || p_free.is_null() {
        unsafe { FreeLibrary(hmod) };
        return out;
    }

    type GetIfTable2Fn = unsafe extern "system" fn(table: *mut *mut u8) -> u32;
    type FreeMibTableFn = unsafe extern "system" fn(mem: *mut u8);
    let get_if_table2: GetIfTable2Fn = unsafe { core::mem::transmute(p_get) };
    let free_mib_table: FreeMibTableFn = unsafe { core::mem::transmute(p_free) };

    let mut tbl_ptr: *mut u8 = ptr::null_mut();
    if unsafe { get_if_table2(&mut tbl_ptr) } == 0 && !tbl_ptr.is_null() {
        unsafe {
            let num_entries =
                u32::from_le_bytes([*tbl_ptr, *tbl_ptr.add(1), *tbl_ptr.add(2), *tbl_ptr.add(3)])
                    as usize;
            let rows_base = tbl_ptr.add(8);
            const ROW_SIZE: usize = 1352;
            for i in 0..num_entries {
                let r = rows_base.add(i * ROW_SIZE);
                let if_type = read_u32(r.add(1128));
                let if_flags = *r.add(1152);
                let oper_status = read_u32(r.add(1156));
                let media_conn = read_u32(r.add(1164));
                let tx_speed = read_u64(r.add(1192));
                let rx_speed = read_u64(r.add(1200));
                let in_octets = read_u64(r.add(1208));
                let out_octets = read_u64(r.add(1280));

                // Skip filter sub-layers (bit 1 = FilterInterface), loopback (24), tunnels (131) & disconnected
                let is_filter = (if_flags & 0x02) != 0;
                let speed = tx_speed.max(rx_speed);
                if !is_filter
                    && if_type != 24
                    && if_type != 131
                    && oper_status == 1
                    && media_conn == 1
                    && speed > 0
                    && speed < u64::MAX
                {
                    let alias = read_wstr(r.add(28), 257);
                    let desc = read_wstr(r.add(542), 257);
                    // Skip virtual filter/QoS clones if alias already seen
                    if !out.iter().any(|x: &NetAdapterInfo| x.alias == alias) {
                        out.push(NetAdapterInfo {
                            alias,
                            desc,
                            link_mbps: speed / 1_000_000,
                            in_bytes: in_octets,
                            out_bytes: out_octets,
                            rx_bps: 0,
                            tx_bps: 0,
                        });
                    }
                }
            }
            free_mib_table(tbl_ptr);
        }
    }
    unsafe { FreeLibrary(hmod) };
    out
}

#[inline]
unsafe fn read_u32(p: *const u8) -> u32 {
    unsafe { u32::from_le_bytes([*p, *p.add(1), *p.add(2), *p.add(3)]) }
}

#[inline]
unsafe fn read_u64(p: *const u8) -> u64 {
    unsafe {
        u64::from_le_bytes([
            *p,
            *p.add(1),
            *p.add(2),
            *p.add(3),
            *p.add(4),
            *p.add(5),
            *p.add(6),
            *p.add(7),
        ])
    }
}

unsafe fn read_wstr(p: *const u8, max_chars: usize) -> String {
    let mut v = Vec::new();
    for i in 0..max_chars {
        let ch = unsafe { u16::from_le_bytes([*p.add(i * 2), *p.add(i * 2 + 1)]) };
        if ch == 0 {
            break;
        }
        v.push(ch);
    }
    from_wide_slice(&v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_system_snapshot_collects() {
        let mut snap = SystemSnapshot::collect_initial();
        assert!(!snap.os.is_empty());
        assert!(!snap.cpu_name.is_empty());
        assert!(snap.cpu_cores >= 1);
        assert!(snap.ram_total > 0);
        assert!(!snap.volumes.is_empty());
        snap.refresh_live();
        assert!(snap.ram_used > 0);
    }
}
