use crate::desktop::is_agent;
use crate::person::person_name;
use crate::{displays, drives};
use std::io;
use std::net::UdpSocket;
use std::process::Command;
use windows::Win32::NetworkManagement::IpHelper::*;
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::Networking::WinSock::AF_UNSPEC;
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Shutdown::LockWorkStation;
use windows::Win32::System::SystemInformation::{
    GetTickCount64, GlobalMemoryStatusEx, MEMORYSTATUSEX,
};
use windows::core::{HSTRING, PCWSTR, w};

/// What somebody who helps wants to know first: names and values.
pub fn information() -> Vec<(String, String)> {
    let mut all = Vec::new();
    let mut add = |name: &str, value: String| all.push((name.to_owned(), value));
    let env = |name| std::env::var(name).unwrap_or_default();
    add("Computer", env("COMPUTERNAME"));
    add(
        "Person",
        person_name().unwrap_or_else(|| "Nobody is signed in".into()),
    );
    let windows = w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion");
    let part = |name| registry(windows, name).unwrap_or_default();
    // Windows 11 still calls itself 10 here. Its builds begin at 22000.
    let build = part(w!("CurrentBuild"));
    let mut name = part(w!("ProductName"));
    if build.parse().is_ok_and(|b: u32| b >= 22000) {
        name = name.replace("Windows 10", "Windows 11");
    }
    let version = part(w!("DisplayVersion"));
    add("System", format!("{name} {version}, build {build}"));
    let processor = w!("HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0");
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let model = registry(processor, w!("ProcessorNameString")).unwrap_or_default();
    add("Processor", format!("{}, {threads} threads", model.trim()));
    let gb = |bytes: u64| format!("{:.1} GB", bytes as f64 / f64::from(1 << 30));
    let mut memory = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: the struct says its own size.
    if unsafe { GlobalMemoryStatusEx(&mut memory) }.is_ok() {
        let (free, total) = (gb(memory.ullAvailPhys), gb(memory.ullTotalPhys));
        add("Memory", format!("{free} free of {total}"));
    }
    for d in drives() {
        let (mut free, mut total) = (0, 0);
        let path = HSTRING::from(&*d);
        // SAFETY: all pointers are valid for the call. It fails for an empty card reader.
        let read = unsafe { GetDiskFreeSpaceExW(&path, Some(&mut free), Some(&mut total), None) };
        if read.is_ok() {
            add(&d, format!("{} free of {}", gb(free), gb(total)));
        }
    }
    for (i, d) in displays().unwrap_or_default().iter().enumerate() {
        let size = format!("{} x {}", d.width, d.height);
        add(&format!("Display {}", i + 1), size);
    }
    // SAFETY: a plain call.
    let minutes = unsafe { GetTickCount64() } / 60_000;
    let (hours, minutes) = (minutes / 60, minutes % 60);
    add("Running for", format!("{hours} h {minutes} min"));
    all
}

fn registry(key: PCWSTR, name: PCWSTR) -> Option<String> {
    let mut words = [0_u16; 256];
    let mut size = size_of_val(&words) as u32;
    // SAFETY: `size` says how much room there is.
    unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key,
            name,
            RRF_RT_REG_SZ,
            None,
            Some(words.as_mut_ptr().cast()),
            Some(&mut size),
        )
    }
    .ok()
    .ok()?;
    let words = words.split(|c| *c == 0).next()?;
    Some(String::from_utf16_lossy(words))
}

/// Shows the lock screen.
pub fn lock() -> Result<(), String> {
    // SAFETY: a plain call.
    unsafe { LockWorkStation() }.map_err(|e| e.message())
}

/// Restarts Windows in ten seconds. This program starts again once this person has signed in, unless
/// it is installed: then it is there before that.
pub fn restart() -> Result<(), String> {
    if !is_agent() {
        start_after_sign_in()?;
    }
    let root = std::env::var_os("SystemRoot").ok_or("Windows gave no folder of its own")?;
    let tool = std::path::Path::new(&root).join("System32\\shutdown.exe");
    let why = "Restarted from another computer through Bloodshare";
    let done = Command::new(tool)
        .args(["/r", "/t", "10", "/c", why])
        .status()
        .map_err(|e| e.to_string())?;
    if !done.success() {
        return Err("Windows does not allow a restart now.".into());
    }
    Ok(())
}

fn start_after_sign_in() -> Result<(), String> {
    let program = std::env::current_exe().map_err(|e| e.to_string())?;
    let command = format!("\"{}\"", program.display());
    let words: Vec<u16> = command.encode_utf16().chain([0]).collect();
    // SAFETY: `words` lives for the call and its size is right.
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\RunOnce"),
            w!("Bloodshare"),
            REG_SZ.0,
            Some(words.as_ptr().cast()),
            size_of_val(&words[..]) as u32,
        )
    }
    .ok()
    .map_err(|e| e.message())
}

/// The hardware addresses of the network cards in use, by which a sleeping computer is woken.
pub fn adapters() -> Vec<[u8; 6]> {
    let mut size = 32 * 1024;
    let mut found = Vec::new();
    loop {
        // Room for `u64`s, as the structs in it need that alignment.
        let mut room = vec![0_u64; (size as usize).div_ceil(8)];
        let first = room.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        let flags = GAA_FLAG_SKIP_UNICAST
            | GAA_FLAG_SKIP_ANYCAST
            | GAA_FLAG_SKIP_MULTICAST
            | GAA_FLAG_SKIP_DNS_SERVER;
        let family = u32::from(AF_UNSPEC.0);
        // SAFETY: `size` says how much room there is.
        let code = unsafe { GetAdaptersAddresses(family, flags, None, Some(first), &mut size) };
        match code {
            0 => {}
            // ERROR_BUFFER_OVERFLOW: `size` now says what is needed.
            111 if size < 1 << 20 => continue,
            _ => return found,
        }
        let mut next = first.cast_const();
        // SAFETY: Windows made a list in `room` that ends with a null pointer.
        while let Some(a) = unsafe { next.as_ref() } {
            let real = matches!(a.IfType, IF_TYPE_ETHERNET_CSMACD | IF_TYPE_IEEE80211);
            if real && a.PhysicalAddressLength == 6 && a.OperStatus == IfOperStatusUp {
                let mut mac = [0; 6];
                mac.copy_from_slice(&a.PhysicalAddress[..6]);
                found.push(mac);
            }
            next = a.Next;
        }
        return found;
    }
}

/// Calls a sleeping computer in this network by the hardware address of its network card.
pub fn wake(mac: [u8; 6]) -> io::Result<()> {
    let socket = UdpSocket::bind("0.0.0.0:0")?;
    socket.set_broadcast(true)?;
    socket.send_to(&call(mac), "255.255.255.255:9")?;
    Ok(())
}

fn call(mac: [u8; 6]) -> Vec<u8> {
    [&[0xFF; 6][..], &mac.repeat(16)].concat()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_computer_can_be_described() {
        let all = information();
        for name in [
            "Computer",
            "System",
            "Processor",
            "Memory",
            "C:\\",
            "Display 1",
        ] {
            let value = &all.iter().find(|(n, _)| n == name).expect(name).1;
            assert!(value.len() > 2, "{name}: {value}");
        }
    }

    #[test]
    fn the_call_is_six_times_ff_and_sixteen_times_the_address() {
        let call = call([1, 2, 3, 4, 5, 6]);
        assert_eq!(call.len(), 102);
        assert_eq!(call[..8], [255, 255, 255, 255, 255, 255, 1, 2]);
        assert_eq!(call[96..], [1, 2, 3, 4, 5, 6]);
    }
}
