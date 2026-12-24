//! How the PC is doing: what slows it down, memory, disk, battery, Wi-Fi and
//! brightness. It only reads, except for the brightness; nothing is deleted or
//! ended here.

use std::time::Duration;

/// Runs one of Ultron's own fixed scripts, never text from anybody else.
pub async fn powershell(script: &str) -> Result<String, String> {
    let mut command = tokio::process::Command::new("powershell");
    command.args(["-NoProfile", "-NonInteractive", "-Command", script]).stdin(std::process::Stdio::null()).kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000);
    let out = tokio::time::timeout(Duration::from_secs(12), command.output()).await.map_err(|_| "Windows did not answer in time")?.map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if out.status.success() || !text.is_empty() { Ok(text) } else { Err(String::from_utf8_lossy(&out.stderr).lines().next().unwrap_or("it did not work").to_string()) }
}

const GB: f64 = 1_073_741_824.0;

/// What an app uses, all its processes together.
#[derive(Debug, Clone, PartialEq)]
pub struct Use {
    pub name: String,
    /// Percent of the whole processor.
    pub busy: f64,
    pub memory: u64,
}

#[derive(Debug, Default, Clone)]
pub struct Health {
    pub busy: f64,
    pub memory_used: u64,
    pub memory_all: u64,
    pub apps: Vec<Use>,
}

fn friendly(exe: &str) -> String {
    let stem = exe.strip_suffix(".exe").or(exe.strip_suffix(".EXE")).unwrap_or(exe);
    match stem.to_lowercase().as_str() {
        "msedge" => "Edge".into(),
        "msedgewebview2" => "Edge WebView (used inside other apps)".into(),
        "ms-teams" => "Teams".into(),
        "chrome" => "Chrome".into(),
        "brave" => "Brave".into(),
        "code" => "VS Code".into(),
        "msmpeng" => "Windows Defender".into(),
        "memory compression" | "memcompression" => "Windows memory compression".into(),
        "olk" | "outlook" => "Outlook".into(),
        "ultron-agent" => "Ultron".into(),
        _ => {
            let mut chars = stem.chars();
            chars.next().map_or(String::new(), |c| c.to_uppercase().chain(chars).collect())
        }
    }
}

fn slow_in_words(health: &Health) -> String {
    let share = if health.memory_all == 0 { 0.0 } else { health.memory_used as f64 / health.memory_all as f64 * 100.0 };
    let mut by_work = health.apps.clone();
    by_work.sort_by(|a, b| b.busy.total_cmp(&a.busy));
    let mut by_memory = health.apps.clone();
    by_memory.sort_by_key(|a| std::cmp::Reverse(a.memory));
    let work: Vec<String> = by_work.iter().filter(|a| a.busy >= 5.0).take(3).map(|a| format!("{} with {:.0} percent", a.name, a.busy)).collect();
    let memory: Vec<String> = by_memory.iter().take(3).map(|a| format!("{} with {:.1} gigabytes", a.name, a.memory as f64 / GB)).collect();
    let verdict = match (health.busy >= 80.0, share >= 85.0) {
        (true, true) => "Both the processor and the memory are nearly full.",
        (true, false) => "The processor is very busy.",
        (false, true) => "The memory is nearly full, which makes everything slow.",
        _ => "Nothing is overloaded right now.",
    };
    let mut words = format!("{verdict} The processor is at {:.0} percent, the memory at {share:.0} percent.", health.busy);
    if !work.is_empty() {
        words += &format!(" Most work: {}.", work.join(", "));
    }
    if !memory.is_empty() {
        words += &format!(" Most memory: {}.", memory.join(", "));
    }
    if let Some(top) = by_memory.first().filter(|a| share >= 85.0 && !a.name.starts_with("Windows")) {
        words += &format!(" Closing {} would help most.", top.name);
    }
    words
}

pub async fn slow() -> Result<String, String> {
    tokio::task::spawn_blocking(system::health).await.map_err(|e| e.to_string())?.map(|h| slow_in_words(&h))
}

pub fn battery() -> String {
    match system::battery() {
        None => "This PC has no battery.".into(),
        Some((percent, charging, minutes)) => {
            let rest = minutes.filter(|_| !charging).map(|m| format!(", enough for about {} hours and {} minutes", m / 60, m % 60)).unwrap_or_default();
            format!("The battery is at {percent} percent{}{rest}.", if charging { " and plugged in" } else { "" })
        }
    }
}

fn folder_size(path: &std::path::Path) -> u64 {
    walkdir::WalkDir::new(path).into_iter().flatten().filter_map(|e| e.metadata().ok()).filter(|m| m.is_file()).map(|m| m.len()).sum()
}

pub async fn space() -> Result<String, String> {
    tokio::task::spawn_blocking(|| {
        let (free, all) = system::disk().ok_or("The disk could not be read.")?;
        let mut words = format!("{:.0} of {:.0} gigabytes are free.", free as f64 / GB, all as f64 / GB);
        let mut places: Vec<(&str, u64)> = vec![("temporary files", folder_size(&std::env::temp_dir()))];
        if let Some(downloads) = dirs::download_dir() {
            places.push(("the Downloads folder", folder_size(&downloads)));
        }
        let big: Vec<String> = places.iter().filter(|(_, size)| *size as f64 > GB / 2.0).map(|(name, size)| format!("{name} take{} {:.1} gigabytes", if name.starts_with("the") { "s" } else { "" }, *size as f64 / GB)).collect();
        if !big.is_empty() {
            words += &format!(" Of what could go, {}.", big.join(" and "));
        }
        Ok(words)
    }).await.map_err(|e| e.to_string())?
}

fn wifi_in_words(said: &str) -> Option<String> {
    let value = |name: &str| said.lines().filter_map(|l| l.split_once(':')).find(|(k, _)| k.trim().eq_ignore_ascii_case(name)).map(|(_, v)| v.trim().to_string());
    let name = value("SSID")?;
    let signal = value("Signal").map(|s| format!(" with a signal of {}", s.replace('%', " percent"))).unwrap_or_default();
    Some(format!("You are on the Wi-Fi {name}{signal}."))
}

pub async fn wifi() -> String {
    let begun = std::time::Instant::now();
    // Whether the internet answers, and how fast.
    let there = tokio::time::timeout(Duration::from_secs(4), tokio::net::TcpStream::connect(("one.one.one.one", 443))).await.is_ok_and(|c| c.is_ok());
    let took = begun.elapsed().as_millis();
    let connection = powershell("netsh wlan show interfaces").await.ok().and_then(|t| wifi_in_words(&t)).unwrap_or_default();
    let internet = if there { format!("The internet works and answers in {took} milliseconds.") } else { "The internet does not answer.".into() };
    format!("{connection} {internet}").trim().to_string()
}

pub async fn brightness_now() -> Option<i32> {
    powershell("(Get-CimInstance -Namespace root/wmi -ClassName WmiMonitorBrightness -ErrorAction Stop | Select-Object -First 1).CurrentBrightness").await.ok()?.trim().parse().ok()
}

/// `change` adds to what it is now, else it is the new value.
pub async fn brightness(value: i32, change: bool) -> Result<String, String> {
    const NO: &str = "This screen does not let Windows change its brightness; use the buttons on the screen.";
    let to = if change { brightness_now().await.ok_or(NO)? + value } else { value }.clamp(5, 100);
    let script = format!(
        "$m = Get-CimInstance -Namespace root/wmi -ClassName WmiMonitorBrightnessMethods -ErrorAction Stop | Select-Object -First 1; \
         Invoke-CimMethod -InputObject $m -MethodName WmiSetBrightness -Arguments @{{Timeout=[uint32]1; Brightness=[byte]{to}}} -ErrorAction Stop | Out-Null; 'OK'"
    );
    match powershell(&script).await {
        Ok(said) if said.contains("OK") => Ok(format!("Brightness is at {to} percent.")),
        _ => Err(NO.into()),
    }
}

pub async fn all() -> String {
    let (slow, space, wifi) = tokio::join!(slow(), space(), wifi());
    [slow.unwrap_or_else(|e| e), space.unwrap_or_else(|e| e), battery(), wifi].join(" ")
}

#[cfg(windows)]
mod system {
    use std::collections::HashMap;

    use windows::{
        Win32::{
            Foundation::{CloseHandle, FILETIME},
            Storage::FileSystem::GetDiskFreeSpaceExW,
            System::{
                Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS},
                Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS},
                ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
                SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
                Threading::{GetProcessTimes, GetSystemTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
            },
        },
        core::w,
    };

    use super::{Health, Use, friendly};

    fn ticks(t: FILETIME) -> u64 {
        u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime)
    }

    /// Every process: its program, processor time and memory.
    fn processes() -> HashMap<u32, (String, u64, u64)> {
        let mut found = HashMap::new();
        unsafe {
            let Ok(list) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return found };
            let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            let mut more = Process32FirstW(list, &mut entry).is_ok();
            while more {
                if let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, entry.th32ProcessID) {
                    let (mut made, mut ended, mut kernel, mut user) = Default::default();
                    let mut memory = PROCESS_MEMORY_COUNTERS::default();
                    let timed = GetProcessTimes(process, &mut made, &mut ended, &mut kernel, &mut user).is_ok();
                    let measured = K32GetProcessMemoryInfo(process, &mut memory, size_of::<PROCESS_MEMORY_COUNTERS>() as u32).as_bool();
                    if timed && measured {
                        let end = entry.szExeFile.iter().position(|c| *c == 0).unwrap_or(entry.szExeFile.len());
                        found.insert(entry.th32ProcessID, (String::from_utf16_lossy(&entry.szExeFile[..end]), ticks(kernel) + ticks(user), memory.WorkingSetSize as u64));
                    }
                    let _ = CloseHandle(process);
                }
                more = Process32NextW(list, &mut entry).is_ok();
            }
            let _ = CloseHandle(list);
        }
        found
    }

    fn system_times() -> Option<(u64, u64)> {
        let (mut idle, mut kernel, mut user) = Default::default();
        unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.ok()?;
        // Kernel time includes the idle time.
        Some((ticks(idle), ticks(kernel) + ticks(user)))
    }

    pub fn health() -> Result<Health, String> {
        const BAD: &str = "Windows did not tell how busy it is.";
        let (idle, all) = system_times().ok_or(BAD)?;
        let before = processes();
        std::thread::sleep(std::time::Duration::from_millis(1_000));
        let after = processes();
        let (idle_now, all_now) = system_times().ok_or(BAD)?;
        let passed = all_now.saturating_sub(all).max(1) as f64;
        let mut apps: HashMap<String, Use> = HashMap::new();
        for (id, (exe, time, memory)) in &after {
            let busy = before.get(id).map_or(0, |(_, old, _)| time.saturating_sub(*old)) as f64 / passed * 100.0;
            let name = friendly(exe);
            let app = apps.entry(name.clone()).or_insert(Use { name, busy: 0.0, memory: 0 });
            app.busy += busy;
            app.memory += memory;
        }
        let mut memory = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        unsafe { GlobalMemoryStatusEx(&mut memory) }.map_err(|_| BAD)?;
        Ok(Health {
            busy: 100.0 - idle_now.saturating_sub(idle) as f64 / passed * 100.0,
            memory_used: memory.ullTotalPhys - memory.ullAvailPhys,
            memory_all: memory.ullTotalPhys,
            apps: apps.into_values().collect(),
        })
    }

    /// Percent, whether it is plugged in, and the minutes left if Windows knows.
    pub fn battery() -> Option<(u8, bool, Option<u32>)> {
        let mut status = SYSTEM_POWER_STATUS::default();
        unsafe { GetSystemPowerStatus(&mut status) }.ok()?;
        (status.BatteryLifePercent <= 100 && status.BatteryFlag & 128 == 0)
            .then(|| (status.BatteryLifePercent, status.ACLineStatus == 1, (status.BatteryLifeTime != u32::MAX).then_some(status.BatteryLifeTime / 60)))
    }

    /// Free and total bytes of the drive Windows is on.
    pub fn disk() -> Option<(u64, u64)> {
        let (mut free, mut all) = (0, 0);
        unsafe { GetDiskFreeSpaceExW(w!("C:\\"), Some(&mut free), Some(&mut all), None) }.ok()?;
        Some((free, all))
    }
}

#[cfg(not(windows))]
mod system {
    pub fn health() -> Result<super::Health, String> {
        Err("Only on Windows.".into())
    }
    pub fn battery() -> Option<(u8, bool, Option<u32>)> {
        None
    }
    pub fn disk() -> Option<(u64, u64)> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_what_slows_it_down() {
        let health = Health {
            busy: 91.0, memory_used: 15 * GB as u64, memory_all: 16 * GB as u64,
            apps: vec![Use { name: "Teams".into(), busy: 40.0, memory: 2 * GB as u64 }, Use { name: "Chrome".into(), busy: 20.0, memory: 5 * GB as u64 }],
        };
        let words = slow_in_words(&health);
        assert!(words.starts_with("Both the processor and the memory") && words.contains("Teams with 40 percent, Chrome with 20 percent") && words.ends_with("Closing Chrome would help most."), "{words}");
        assert_eq!(wifi_in_words("    Name : Wi-Fi\n    SSID                   : Home : 5G\n    BSSID : aa\n    Signal                 : 88%\n").unwrap(), "You are on the Wi-Fi Home : 5G with a signal of 88 percent.");
    }

    #[cfg(windows)]
    #[test]
    fn reads_this_pc() {
        let health = system::health().unwrap();
        assert!((0.0..=100.5).contains(&health.busy) && health.memory_used < health.memory_all && health.apps.len() > 5);
        let (free, all) = system::disk().unwrap();
        assert!(free < all);
        println!("{}\n{}", slow_in_words(&health), battery());
    }
}
