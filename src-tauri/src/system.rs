use crate::models::{JavaRuntime, OptimizationPreset, SystemTelemetry};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use sysinfo::{Pid, ProcessesToUpdate, System};

use std::sync::{Mutex, OnceLock};

static TELEMETRY_SYS: OnceLock<Mutex<System>> = OnceLock::new();

/// Collects real system memory, CPU, and AmoraLauncher's own minimal RAM footprint.
pub fn collect_system_telemetry() -> SystemTelemetry {
    let pid = Pid::from_u32(std::process::id());
    let sys_mutex = TELEMETRY_SYS.get_or_init(|| {
        let mut s = System::new();
        s.refresh_cpu_list(sysinfo::CpuRefreshKind::nothing());
        s.refresh_memory();
        s.refresh_processes(ProcessesToUpdate::Some(&[pid]), true);
        Mutex::new(s)
    });

    let (total_ram_mb, available_ram_mb, launcher_ram_mb, cpu_cores) =
        if let Ok(mut sys) = sys_mutex.lock() {
            sys.refresh_memory();
            sys.refresh_processes(ProcessesToUpdate::Some(&[pid]), true);
            (
                (sys.total_memory() / (1024 * 1024)).max(2048),
                (sys.available_memory() / (1024 * 1024)).max(1024),
                sys.process(pid)
                    .map(|p| p.memory() / (1024 * 1024))
                    .unwrap_or(28)
                    .max(12),
                sys.cpus().len().max(1),
            )
        } else {
            (8192, 4096, 28, 4)
        };

    // Sweet-spot allocation: enough for smooth chunk gen without starving the OS or causing GC pauses
    let recommended_ram_mb = if total_ram_mb <= 4096 {
        2048
    } else if total_ram_mb <= 8192 {
        3584
    } else if total_ram_mb <= 16384 {
        4096
    } else {
        6144
    };

    SystemTelemetry {
        total_ram_mb,
        available_ram_mb,
        recommended_ram_mb,
        launcher_ram_mb,
        cpu_cores,
        os_name: System::name().unwrap_or_else(|| std::env::consts::OS.to_string()),
        arch: std::env::consts::ARCH.to_string(),
    }
}

/// Determines the required Java major release for a given Minecraft version.
pub fn required_java_for_mc(mc_version: &str) -> u32 {
    let clean = mc_version.split('-').next().unwrap_or(mc_version);
    let parts: Vec<u32> = clean
        .split('.')
        .filter_map(|segment| segment.parse::<u32>().ok())
        .collect();

    match parts.as_slice() {
        // 26.x+ Mojang year-based versioning -> Java 25 (class file version 69)
        [major, ..] if *major >= 26 => 25,
        [major, ..] if *major >= 21 => 21,
        // 1.20.5+ and 1.21.x -> Java 21
        [1, minor, patch] if *minor > 20 || (*minor == 20 && *patch >= 5) => 21,
        [1, minor] if *minor >= 21 => 21,
        // 1.17 to 1.20.4 -> Java 17
        [1, minor, ..] if *minor >= 17 => 17,
        // 1.16.5 and older -> Java 8
        [1, ..] => 8,
        // Modern snapshots default to Java 25
        _ => 25,
    }
}

/// Scans standard OS locations, JAVA_HOME, and PATH for installed Java runtimes.
pub fn detect_java_runtimes() -> Vec<JavaRuntime> {
    let mut candidates: Vec<PathBuf> = Vec::new();

    if let Ok(java_home) = std::env::var("JAVA_HOME") {
        candidates.push(Path::new(&java_home).join(java_bin_relpath()));
    }

    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            candidates.push(dir.join(java_exe_name()));
        }
    }

    let extra_roots = [
        "/usr/lib/jvm",
        "/usr/java",
        "/opt/java",
        "C:\\Program Files\\Eclipse Adoptium",
        "C:\\Program Files\\Java",
        "C:\\Program Files\\Microsoft",
        "/Library/Java/JavaVirtualMachines",
    ];

    for root in extra_roots {
        let root_path = Path::new(root);
        if let Ok(entries) = std::fs::read_dir(root_path) {
            for entry in entries.flatten() {
                let path = entry.path();
                candidates.push(path.join(java_bin_relpath()));
                candidates.push(path.join("Contents/Home").join(java_bin_relpath()));
            }
        }
    }

    let mut seen = HashSet::new();
    let mut runtimes = Vec::new();

    for candidate in candidates {
        let Ok(canonical) = std::fs::canonicalize(&candidate) else {
            continue;
        };
        let path_str = canonical.to_string_lossy().to_string();
        if !seen.insert(path_str.clone()) {
            continue;
        }
        if let Some(runtime) = probe_java_binary(&canonical, path_str) {
            runtimes.push(runtime);
        }
    }

    runtimes.sort_by_key(|a| std::cmp::Reverse(a.major));
    runtimes
}

fn java_exe_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "java.exe"
    } else {
        "java"
    }
}

fn java_bin_relpath() -> &'static str {
    if cfg!(target_os = "windows") {
        "bin\\java.exe"
    } else {
        "bin/java"
    }
}

fn probe_java_binary(bin_path: &Path, display_path: String) -> Option<JavaRuntime> {
    let mut cmd = Command::new(bin_path);
    cmd.arg("-version");
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let output = cmd.output().ok()?;
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let combined = format!("{}\n{}", stderr, stdout);

    let first_line = combined.lines().next()?.trim();
    let version = extract_quoted(first_line).unwrap_or_else(|| "Unknown".to_string());
    let major = parse_java_major(&version);
    if major == 0 {
        return None;
    }

    let lower = combined.to_lowercase();
    let vendor = if lower.contains("temurin") || lower.contains("adoptium") {
        "Eclipse Temurin"
    } else if lower.contains("graalvm") {
        "GraalVM"
    } else if lower.contains("zulu") {
        "Azul Zulu"
    } else if lower.contains("corretto") {
        "Amazon Corretto"
    } else if lower.contains("openjdk") {
        "OpenJDK"
    } else {
        "Oracle / Java SE"
    }
    .to_string();

    let is_64bit = lower.contains("64-bit");

    Some(JavaRuntime {
        path: display_path,
        version,
        major,
        vendor,
        is_64bit,
    })
}

fn extract_quoted(line: &str) -> Option<String> {
    let start = line.find('"')? + 1;
    let rest = &line[start..];
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

pub fn parse_java_major(version: &str) -> u32 {
    let mut segments = version.split(|c: char| !c.is_ascii_digit());
    let first = segments.next().and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
    if first == 1 {
        segments.next().and_then(|s| s.parse::<u32>().ok()).unwrap_or(8)
    } else {
        first
    }
}

/// Probes a specific Java executable path and returns its major version if detectable.
pub fn probe_java_major(bin_path: &Path) -> Option<u32> {
    probe_java_binary(bin_path, bin_path.to_string_lossy().to_string()).map(|r| r.major)
}

/// Builds ultra-tuned JVM garbage collection and memory arguments tailored to RAM, Java version, and preset.
pub fn build_optimized_jvm_flags(
    allocated_ram_mb: u64,
    java_major: u32,
    preset: &OptimizationPreset,
    jvm_mode: &str,
    custom_args: &str,
) -> Vec<String> {
    let clamped_ram = allocated_ram_mb.clamp(1024, 32768);
    let mut flags = vec![
        format!("-Xmx{}M", clamped_ram),
        format!(
            "-Xms{}M",
            match preset {
                OptimizationPreset::LowResource => (clamped_ram / 2).max(512),
                _ => clamped_ram,
            }
        ),
        "-XX:+UnlockExperimentalVMOptions".to_string(),
        "-XX:+DisableExplicitGC".to_string(),
        "-Dfml.ignorePatchDiscrepancies=true".to_string(),
    ];

    if *preset != OptimizationPreset::LowResource && jvm_mode != "low_ram" {
        flags.push("-XX:+AlwaysPreTouch".to_string());
    }

    let use_zgc = jvm_mode == "zgc"
        || (jvm_mode == "auto_optimized"
            && java_major >= 21
            && clamped_ram >= 4096
            && *preset == OptimizationPreset::Turbo);

    if use_zgc {
        // Generational ZGC is default in JDK 24+ and -XX:+ZGenerational was removed in JDK 24/25.
        flags.push("-XX:+UseZGC".to_string());
        if (21..24).contains(&java_major) {
            flags.push("-XX:+ZGenerational".to_string());
        }
    } else if (*preset == OptimizationPreset::LowResource || jvm_mode == "low_ram")
        && jvm_mode != "aikar_g1gc"
    {
        // Minimal overhead G1GC for tight memory machines
        flags.extend([
            "-XX:+UseG1GC".to_string(),
            "-XX:MaxGCPauseMillis=50".to_string(),
            "-XX:G1HeapRegionSize=16M".to_string(),
            "-XX:+UseStringDeduplication".to_string(),
        ]);
    } else {
        // Tuned Aikar's G1GC flags for steady Minecraft chunk allocation
        flags.extend([
            "-XX:+UseG1GC".to_string(),
            "-XX:+ParallelRefProcEnabled".to_string(),
            "-XX:MaxGCPauseMillis=200".to_string(),
            "-XX:G1NewSizePercent=30".to_string(),
            "-XX:G1MaxNewSizePercent=40".to_string(),
            "-XX:G1HeapRegionSize=8M".to_string(),
            "-XX:G1ReservePercent=20".to_string(),
            "-XX:G1HeapWastePercent=5".to_string(),
            "-XX:G1MixedGCCountTarget=4".to_string(),
            "-XX:InitiatingHeapOccupancyPercent=15".to_string(),
            "-XX:G1MixedGCLiveThresholdPercent=90".to_string(),
            "-XX:SurvivorRatio=32".to_string(),
        ]);
    }

    for extra in custom_args.split_whitespace() {
        flags.push(extra.to_string());
    }

    flags
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_mc_versions_to_correct_java() {
        assert_eq!(required_java_for_mc("26.3"), 25);
        assert_eq!(required_java_for_mc("1.21.4"), 21);
        assert_eq!(required_java_for_mc("1.20.6"), 21);
        assert_eq!(required_java_for_mc("1.20.4"), 17);
        assert_eq!(required_java_for_mc("1.18.2"), 17);
        assert_eq!(required_java_for_mc("1.16.5"), 8);
        assert_eq!(required_java_for_mc("1.8.9"), 8);
    }

    #[test]
    fn parses_legacy_and_modern_java_versions() {
        assert_eq!(parse_java_major("1.8.0_412"), 8);
        assert_eq!(parse_java_major("17.0.12"), 17);
        assert_eq!(parse_java_major("21.0.5"), 21);
    }

    #[test]
    fn selects_generational_zgc_on_java21_turbo() {
        let flags = build_optimized_jvm_flags(4096, 21, &OptimizationPreset::Turbo, "auto_optimized", "");
        assert!(flags.iter().any(|f| f == "-XX:+UseZGC"));
        assert!(flags.iter().any(|f| f == "-XX:+ZGenerational"));
    }
}
