//! Detects the hardware and software of this computer for compatibility reports.

use serde::Serialize;
use std::fs;
use std::process::Command;

/// Opens a web page in the default browser; only http(s) links are accepted.
#[tauri::command]
pub fn open_url(url: String) -> Result<(), String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("Only web links can be opened".into());
    }
    Command::new("xdg-open")
        .arg(url)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Cannot open the browser: {e}"))
}

#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SystemInfo {
    pub distro: String,
    pub kernel: String,
    pub cpu: String,
    pub cpu_vendor: String,
    pub gpu_model: String,
    pub gpu_vendor: String,
    pub driver_version: String,
    pub desktop: String,
    pub display_server: String,
    pub architecture: String,
    pub ram_gb: u64,
}

pub(crate) fn running_in_flatpak() -> bool {
    std::env::var_os("FLATPAK_ID").is_some()
}

pub(crate) fn os_release_text() -> Result<String, String> {
    let path = if running_in_flatpak() { "/run/host/etc/os-release" } else { "/etc/os-release" };
    fs::read_to_string(path).map_err(|e| format!("Cannot read {path}: {e}"))
}

fn os_release() -> String {
    let text = os_release_text().unwrap_or_default();
    text.lines()
        .find_map(|l| l.strip_prefix("PRETTY_NAME="))
        .map(|v| v.trim_matches('"').to_string())
        .unwrap_or_default()
}

fn field(text: &str, key: &str) -> String {
    text.lines().find(|l| l.starts_with(key)).and_then(|l| l.split_once(':')).map(|(_, v)| v.trim().to_string()).unwrap_or_default()
}

/// "Intel(R) Core(TM) i7-9700K CPU @ 3.60GHz" -> "Intel Core i7-9700K"; "AMD FX(tm)-8350 Eight-Core Processor" -> "AMD FX-8350".
fn clean_cpu(raw: &str) -> String {
    let text = ["(R)", "(TM)", "(tm)", "(r)"].iter().fold(raw.to_string(), |t, m| t.replace(m, ""));
    let mut words = Vec::new();
    for word in text.split_whitespace() {
        let lower = word.to_lowercase();
        if word == "@" || lower == "with" || lower == "w/" || lower.starts_with("@") {
            break;
        }
        if lower == "cpu" || lower == "processor" || lower.ends_with("-core") || lower == "core" && words.last().is_some_and(|w: &&str| w.chars().all(|c| c.is_ascii_digit())) {
            continue;
        }
        words.push(word);
    }
    if words.is_empty() { raw.trim().to_string() } else { words.join(" ") }
}

/// "7.3.3-200.fc44.x86_64" -> "7.3.3" (the form used by the website).
fn clean_kernel(raw: &str) -> String {
    let start = raw.find(|c: char| c.is_ascii_digit()).unwrap_or(0);
    let version: String = raw[start..].chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    let version = version.trim_end_matches('.');
    if version.contains('.') { version.to_string() } else { raw.trim().to_string() }
}

/// "Fedora Linux 44 (KDE Plasma Desktop Edition)" -> "Fedora Linux 44"; drops desktop editions and the architecture.
fn clean_distro(raw: &str) -> String {
    let mut text = String::new();
    let mut depth = 0;
    for c in raw.chars() {
        match c {
            '(' => depth += 1,
            ')' if depth > 0 => depth -= 1,
            _ if depth == 0 => text.push(c),
            _ => {}
        }
    }
    let mut words: Vec<&str> = text.split_whitespace().collect();
    if let Some(i) = words.iter().position(|w| ["x86_64", "aarch64", "amd64"].contains(&w.to_lowercase().as_str())) {
        words.truncate(i);
    }
    const EDITIONS: [&str; 14] = ["edition", "spin", "desktop", "kde", "gnome", "xfce", "plasma", "workstation", "silverblue", "kinoite", "cinnamon", "mate", "lxqt", "budgie"];
    while words.len() > 2 && words.last().is_some_and(|w| EDITIONS.contains(&w.to_lowercase().as_str())) {
        words.pop();
    }
    if words.is_empty() { raw.trim().to_string() } else { words.join(" ") }
}

/// "AMD Radeon RX 7600" -> "Radeon RX 7600": the vendor has its own field.
fn clean_gpu(raw: &str) -> String {
    let text = ["(R)", "(TM)", "(tm)"].iter().fold(raw.to_string(), |t, m| t.replace(m, ""));
    let mut words: Vec<&str> = text.split_whitespace().collect();
    while words.len() > 1 && ["advanced", "micro", "devices,", "devices", "inc.", "corporation", "amd", "ati", "nvidia", "intel", "[amd/ati]"].contains(&words[0].to_lowercase().as_str()) {
        words.remove(0);
    }
    words.join(" ")
}

fn gpu() -> (String, String) {
    let (model, vendor) = gpu_raw();
    (clean_gpu(&model), vendor)
}

fn gpu_raw() -> (String, String) {
    let vendor_of = |text: &str| match () {
        _ if text.contains("NVIDIA") => "NVIDIA",
        _ if text.contains("AMD") || text.contains("ATI") || text.contains("Advanced Micro") => "AMD",
        _ if text.contains("Intel") => "Intel",
        _ => "",
    };
    let (model, short) = lspci_gpu(&vendor_of);
    match mesa_renderer() {
        Some(name) if short.is_empty() || vendor_of(&name) == short => {
            let vendor = if short.is_empty() { vendor_of(&name).to_string() } else { short };
            (name, vendor)
        }
        _ => (model, short),
    }
}

/// The GPU name the driver itself reports (e.g. "AMD Radeon RX 7600"); lspci lists every chip of a PCI id family.
fn mesa_renderer() -> Option<String> {
    let out = Command::new("glxinfo").arg("-B").output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let raw = text.lines().find_map(|l| l.trim().strip_prefix("OpenGL renderer string:"))?.trim().to_string();
    let name = raw.split(" (").next()?.split("/PCIe").next()?.trim().trim_start_matches("Mesa ").replace("(R)", "").replace("(TM)", "");
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    (!name.is_empty() && !name.to_lowercase().contains("llvmpipe") && !name.to_lowercase().contains("software")).then_some(name)
}

fn lspci_gpu(vendor_of: &dyn Fn(&str) -> &'static str) -> (String, String) {
    if let Ok(out) = Command::new("lspci").arg("-mm").output() {
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            if line.contains("VGA compatible") || line.contains("3D controller") {
                let parts: Vec<&str> = line.split('"').collect();
                if let (Some(vendor), Some(device)) = (parts.get(3), parts.get(5)) {
                    let device = device.rsplit(['[', ']']).nth(1).unwrap_or(device);
                    let short = vendor_of(vendor);
                    let model = if short.is_empty() { format!("{vendor} {device}") } else { format!("{short} {device}") };
                    return (model.trim().to_string(), short.to_string());
                }
            }
        }
    }
    for card in fs::read_dir("/sys/class/drm").into_iter().flatten().flatten() {
        if let Ok(id) = fs::read_to_string(card.path().join("device/vendor")) {
            let vendor = match id.trim() {
                "0x10de" => "NVIDIA",
                "0x1002" => "AMD",
                "0x8086" => "Intel",
                _ => continue,
            };
            return (String::new(), vendor.to_string());
        }
    }
    (String::new(), String::new())
}

fn driver() -> String {
    if let Ok(text) = fs::read_to_string("/proc/driver/nvidia/version") {
        if let Some(v) = text.split_whitespace().skip_while(|w| *w != "Module").nth(1) {
            return v.to_string();
        }
    }
    Command::new("glxinfo")
        .arg("-B")
        .output()
        .ok()
        .and_then(|o| String::from_utf8_lossy(&o.stdout).lines().find(|l| l.contains("OpenGL version string")).map(|l| {
            let v = l.split_once(':').map(|x| x.1.trim()).unwrap_or_default();
            v.find("Mesa").map_or(v, |i| &v[i..]).to_string()
        }))
        .unwrap_or_default()
}

#[tauri::command]
pub async fn system_info() -> SystemInfo {
    tauri::async_runtime::spawn_blocking(|| {
        let cpuinfo = fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
        let cpu = clean_cpu(&field(&cpuinfo, "model name"));
        let cpu_vendor = match field(&cpuinfo, "vendor_id").as_str() {
            "AuthenticAMD" => "AMD",
            "GenuineIntel" => "Intel",
            _ => "",
        }
        .to_string();
        let ram_kb: u64 = field(&fs::read_to_string("/proc/meminfo").unwrap_or_default(), "MemTotal").split_whitespace().next().and_then(|v| v.parse().ok()).unwrap_or(0);
        let (gpu_model, gpu_vendor) = gpu();
        let env = |k: &str| std::env::var(k).unwrap_or_default();
        SystemInfo {
            distro: clean_distro(&os_release()),
            kernel: clean_kernel(fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default().trim()),
            cpu,
            cpu_vendor,
            gpu_model,
            gpu_vendor,
            driver_version: driver(),
            desktop: env("XDG_CURRENT_DESKTOP"),
            display_server: env("XDG_SESSION_TYPE").to_lowercase().replace("tty", ""),
            architecture: std::env::consts::ARCH.to_string(),
            ram_gb: (ram_kb as f64 / 1024.0 / 1024.0).ceil() as u64,
        }
    })
    .await
    .unwrap_or_default()
}

#[tauri::command]
pub fn is_flatpak() -> bool {
    running_in_flatpak()
}

#[tauri::command]
pub fn is_copr_build() -> bool {
    option_env!("PENGUINDB_COPR_BUILD") == Some("1")
}

#[cfg(test)]
mod tests {
    #[test]
    #[ignore = "reads this machine"]
    fn detects_this_machine() {
        let (model, vendor) = super::gpu();
        println!("{} | {} | gpu={model} ({vendor}) | drv={} | cpu={} | arch={}", super::os_release(), std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap().trim(), super::driver(), super::field(&std::fs::read_to_string("/proc/cpuinfo").unwrap(), "model name"), std::env::consts::ARCH);
    }
}

#[cfg(test)]
mod cpu_tests {
    use super::clean_cpu;

    #[test]
    fn cleans_cpu_names() {
        assert_eq!(clean_cpu("AMD FX(tm)-8350 Eight-Core Processor"), "AMD FX-8350");
        assert_eq!(clean_cpu("Intel(R) Core(TM) i7-9700K CPU @ 3.60GHz"), "Intel Core i7-9700K");
        assert_eq!(clean_cpu("AMD Ryzen 7 5800X 8-Core Processor"), "AMD Ryzen 7 5800X");
        assert_eq!(clean_cpu("AMD Ryzen 7 7840U w/ Radeon 780M Graphics"), "AMD Ryzen 7 7840U");
        assert_eq!(super::clean_kernel("7.3.3-200.fc44.x86_64"), "7.3.3");
        assert_eq!(super::clean_kernel("6.17.2-2-cachyos"), "6.17.2");
        assert_eq!(super::clean_distro("Fedora Linux 44 (KDE Plasma Desktop Edition)"), "Fedora Linux 44");
        assert_eq!(super::clean_distro("Linux Mint 22 Cinnamon"), "Linux Mint 22");
        assert_eq!(super::clean_distro("Arch Linux"), "Arch Linux");
        assert_eq!(super::clean_distro("Ubuntu 24.04.1 LTS"), "Ubuntu 24.04.1 LTS");
        assert_eq!(super::clean_gpu("AMD Radeon RX 7600"), "Radeon RX 7600");
        assert_eq!(super::clean_gpu("NVIDIA GeForce RTX 3070"), "GeForce RTX 3070");
        assert_eq!(clean_cpu("13th Gen Intel(R) Core(TM) i7-13700K"), "13th Gen Intel Core i7-13700K");
    }
}
