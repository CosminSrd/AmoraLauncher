use crate::models::CrashReport;
use std::path::Path;
use std::time::{Duration, SystemTime};

/// Finds the most recent crash report written in `instances/<id>/crash-reports/` after `since` (or last 3 minutes).
fn read_recent_crash_file(
    instance_dir: &Path,
    since: Option<SystemTime>,
) -> Option<(String, String)> {
    let dir = instance_dir.join("crash-reports");
    let entries = std::fs::read_dir(dir).ok()?;
    let now = SystemTime::now();
    let cutoff = since.unwrap_or_else(|| now - Duration::from_secs(180));

    let mut newest: Option<(SystemTime, std::path::PathBuf)> = None;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        let Ok(modified) = meta.modified() else { continue };
        if modified < cutoff {
            continue;
        }
        if newest.as_ref().is_none_or(|(t, _)| modified > *t) {
            newest = Some((modified, path));
        }
    }

    let (_, path) = newest?;
    let content = std::fs::read_to_string(&path).ok()?;
    Some((path.to_string_lossy().to_string(), content))
}

fn find_matching_line(text: &str, patterns: &[&str]) -> Option<String> {
    for line in text.lines() {
        let lower = line.to_lowercase();
        if patterns.iter().any(|p| lower.contains(p)) {
            let trimmed = line.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.chars().take(180).collect());
            }
        }
    }
    None
}

/// Analyzes Minecraft's stdout/stderr log buffer and recent crash-report files to produce
/// a clear, human-friendly diagnosis in Spanish with an actionable recommendation.
pub fn analyze_minecraft_crash(
    exit_code: i32,
    log_lines: &[String],
    instance_dir: &Path,
) -> CrashReport {
    analyze_minecraft_crash_since(exit_code, log_lines, instance_dir, None)
}

pub fn analyze_minecraft_crash_since(
    exit_code: i32,
    log_lines: &[String],
    instance_dir: &Path,
    started_at: Option<SystemTime>,
) -> CrashReport {
    let recent_file = read_recent_crash_file(instance_dir, started_at);
    let report_file = recent_file.as_ref().map(|(p, _)| p.clone());

    let mut combined = log_lines.join("\n");
    if let Some((_, ref file_text)) = recent_file {
        combined.push('\n');
        combined.push_str(file_text);
    }
    let lower = combined.to_lowercase();

    // 1. Out of Memory
    if lower.contains("outofmemoryerror") || lower.contains("java heap space") || lower.contains("gc overhead limit exceeded") {
        return CrashReport {
            title: "Memoria RAM insuficiente (OutOfMemoryError)".to_string(),
            summary: "Minecraft se quedó sin memoria RAM asignada durante la carga o la partida.".to_string(),
            suggestion: "Ve a la pestaña Recursos y sube el slider de RAM (recomendado 4.0 GB para Fabric/Vanilla o 6.0 GB para modpacks pesados).".to_string(),
            exit_code,
            suspect_line: find_matching_line(&combined, &["outofmemoryerror", "java heap space"]),
            report_file,
        };
    }

    // 2. Incompatible Java / ASM Class Version
    if lower.contains("unsupported class file major version") || lower.contains("unsupportedclassversionerror") {
        return CrashReport {
            title: "Versión de Java o Modloader incompatible".to_string(),
            summary: "El cargador o un mod intentó leer bytecode de una versión de Java distinta a la soportada.".to_string(),
            suggestion: "En la pestaña Recursos deja Java en 'Selección automática por versión' y evita usar mods desactualizados para esta versión de Minecraft.".to_string(),
            exit_code,
            suspect_line: find_matching_line(&combined, &["unsupported class file", "unsupportedclassversionerror"]),
            report_file,
        };
    }

    // 3. Missing Mod Dependency / Fabric API
    if lower.contains("could not find required mod")
        || lower.contains("missingmodsexception")
        || lower.contains("mod resolution failed")
        || lower.contains("requires version")
        || lower.contains("incompatible mods found")
    {
        return CrashReport {
            title: "Falta una dependencia o hay un mod incompatible".to_string(),
            summary: "Uno de los mods activos requiere otra librería (como Fabric API) o fue compilado para otra versión de Minecraft.".to_string(),
            suggestion: "Revisa la pestaña Mods y desactiva el mod mencionado abajo, o añade la dependencia que pide en la línea de error.".to_string(),
            exit_code,
            suspect_line: find_matching_line(
                &combined,
                &[
                    "could not find required mod",
                    "requires version",
                    "incompatible mods",
                    "missingmodsexception",
                    "install ",
                ],
            ),
            report_file,
        };
    }

    // 4. Mixin Conflict
    if lower.contains("mixintransformererror") || lower.contains("mixinapplyerror") || lower.contains("invalidinjectionexception") {
        return CrashReport {
            title: "Conflicto entre mods (Mixin Error)".to_string(),
            summary: "Dos mods intentaron modificar el mismo código interno de Minecraft al mismo tiempo.".to_string(),
            suggestion: "Comprueba la línea de error para identificar el mod en conflicto y desactívalo desde la pestaña Mods (ej. OptiFine suele chocar con Sodium).".to_string(),
            exit_code,
            suspect_line: find_matching_line(&combined, &["mixin", "caused by:"]),
            report_file,
        };
    }

    // 5. Native JVM / Access Violation Crash
    if lower.contains("exception_access_violation")
        || lower.contains("sigsegv")
        || lower.contains("hs_err_pid")
        || lower.contains("fatal error has been detected by the java runtime")
    {
        return CrashReport {
            title: "Cierre nativo crítico de la JVM (SIGSEGV / Access Violation)".to_string(),
            summary: "Java sufrió un fallo a nivel de sistema o controlador nativo (GPU, audio o librería C++).".to_string(),
            suggestion: "Actualiza drivers gráficos, reduce el uso de mods nativos o revisa si hay un archivo hs_err_pid*.log en la carpeta de la instancia.".to_string(),
            exit_code,
            suspect_line: find_matching_line(
                &combined,
                &["exception_access_violation", "sigsegv", "hs_err_pid", "problematic frame"],
            ),
            report_file,
        };
    }

    // 6. OpenGL / GPU Driver Crash
    if lower.contains("glfw error")
        || lower.contains("pixel format not accelerated")
        || lower.contains("opengl error")
        || lower.contains("opengl context")
        || lower.contains("atio6axx.dll")
        || lower.contains("nvoglv64.dll")
        || lower.contains("ig75icd64.dll")
    {
        return CrashReport {
            title: "Error de gráficos OpenGL / Drivers de GPU".to_string(),
            summary: "El controlador de tu tarjeta gráfica rechazó la inicialización de la ventana OpenGL de Minecraft.".to_string(),
            suggestion: "Actualiza los drivers de tu GPU (NVIDIA, AMD o Intel). Si usas un shader muy pesado, prueba a desactivarlo.".to_string(),
            exit_code,
            suspect_line: find_matching_line(
                &combined,
                &["glfw error", "pixel format", "opengl error", "opengl context", "atio6axx", "nvoglv64"],
            ),
            report_file,
        };
    }

    // 7. Missing Class / Binary Incompatibility between mods
    if lower.contains("classnotfoundexception")
        || lower.contains("noclassdeffounderror")
        || lower.contains("nosuchmethoderror")
    {
        return CrashReport {
            title: "Incompatibilidad de versión entre mods (Clase o método ausente)".to_string(),
            summary: "Un mod intentó usar una clase o función que no existe en esta versión de Minecraft o de otra librería.".to_string(),
            suggestion: "Revisa que todos tus mods coincidan exactamente con tu versión de Minecraft y loader, o desactiva el último mod instalado.".to_string(),
            exit_code,
            suspect_line: find_matching_line(
                &combined,
                &["classnotfoundexception", "noclassdeffounderror", "nosuchmethoderror"],
            ),
            report_file,
        };
    }

    // 8. Disk full / Locked world
    if lower.contains("no space left on device") {
        return CrashReport {
            title: "Espacio insuficiente en disco".to_string(),
            summary: "No queda espacio libre en el disco para guardar archivos o mundos de Minecraft.".to_string(),
            suggestion: "Libera espacio en disco y vuelve a iniciar el juego.".to_string(),
            exit_code,
            suspect_line: find_matching_line(&combined, &["no space left on device"]),
            report_file,
        };
    }

    if lower.contains("session.lock") {
        return CrashReport {
            title: "Mundo bloqueado por otra instancia (session.lock)".to_string(),
            summary: "Otro proceso de Minecraft está usando el mismo mundo o perfil al mismo tiempo.".to_string(),
            suggestion: "Cierra cualquier otra ventana de Minecraft abierta y vuelve a intentarlo.".to_string(),
            exit_code,
            suspect_line: find_matching_line(&combined, &["session.lock"]),
            report_file,
        };
    }

    // 9. Generic fallback extracting the cleanest Java exception line
    let suspect = find_matching_line(&combined, &["caused by:", "exception", "fatal error", "fatal"]);
    CrashReport {
        title: format!("Minecraft se cerró inesperadamente (código {})", exit_code),
        summary: "El proceso de Java finalizó con un error no estándar.".to_string(),
        suggestion: "Abre la pestaña Consola para inspeccionar el detalle completo o prueba desactivando el último mod añadido.".to_string(),
        exit_code,
        suspect_line: suspect,
        report_file,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnoses_oom_crash_in_spanish() {
        let logs = vec![
            "[main/ERROR]: Caught exception".to_string(),
            "java.lang.OutOfMemoryError: Java heap space".to_string(),
        ];
        let report = analyze_minecraft_crash(1, &logs, Path::new("/nonexistent"));
        assert!(report.title.contains("OutOfMemoryError"));
        assert!(report.suspect_line.unwrap().contains("Java heap space"));
    }

    #[test]
    fn diagnoses_missing_mod_dependency() {
        let logs = vec![
            "Incompatible mods found!".to_string(),
            "Mod 'Iris' requires version 1.21.4 of 'sodium'".to_string(),
        ];
        let report = analyze_minecraft_crash(1, &logs, Path::new("/nonexistent"));
        assert!(report.title.contains("mod incompatible"));
    }
}
