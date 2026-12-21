//! Safe inspection of macOS `.app` application bundles.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use serde::Serialize;

/// Metadata extracted from a macOS `.app` bundle without executing anything.
#[derive(Debug, Clone, Serialize)]
pub struct AppBundleInfo {
    pub bundle_path: PathBuf,
    pub info_plist_path: PathBuf,
    pub plist_properties: BTreeMap<String, String>,
    pub plist_warning: Option<String>,
    pub main_executable: PathBuf,
    pub frameworks: Vec<String>,
}

/// Inspects a macOS `.app` bundle directory (`Contents/Info.plist`, `Contents/MacOS`, `Contents/Frameworks`).
pub fn inspect_app_bundle(bundle_dir: &Path) -> Result<AppBundleInfo> {
    let contents_dir = bundle_dir.join("Contents");
    if !contents_dir.is_dir() {
        bail!(
            "{} does not look like a macOS .app bundle (missing Contents/ directory)",
            bundle_dir.display()
        );
    }

    let info_plist_path = contents_dir.join("Info.plist");
    let mut plist_properties = BTreeMap::new();
    let mut plist_warning = None;

    if info_plist_path.is_file() {
        let bytes = std::fs::read(&info_plist_path)
            .with_context(|| format!("failed to read {}", info_plist_path.display()))?;
        if bytes.starts_with(b"bplist") {
            plist_warning = Some(
                "Info.plist is in binary plist format (bplist); XML property extraction skipped"
                    .to_string(),
            );
        } else {
            let text = String::from_utf8_lossy(&bytes);
            plist_properties = parse_xml_plist_strings(&text);
        }
    } else {
        plist_warning = Some("Contents/Info.plist not found".to_string());
    }

    let macos_dir = contents_dir.join("MacOS");
    if !macos_dir.is_dir() {
        bail!(
            "{} is missing Contents/MacOS directory",
            bundle_dir.display()
        );
    }

    let main_executable = resolve_main_executable(&macos_dir, &plist_properties)?;
    let frameworks = list_frameworks(&contents_dir.join("Frameworks"));

    Ok(AppBundleInfo {
        bundle_path: bundle_dir.to_path_buf(),
        info_plist_path,
        plist_properties,
        plist_warning,
        main_executable,
        frameworks,
    })
}

fn resolve_main_executable(macos_dir: &Path, props: &BTreeMap<String, String>) -> Result<PathBuf> {
    if let Some(exec_name) = props.get("CFBundleExecutable") {
        // Prevent path traversal out of Contents/MacOS.
        if exec_name.contains('/') || exec_name.contains('\\') || exec_name == ".." {
            bail!("unsafe CFBundleExecutable value: {exec_name}");
        }
        let candidate = macos_dir.join(exec_name);
        if candidate.is_file() {
            return Ok(candidate);
        }
        bail!(
            "CFBundleExecutable '{exec_name}' not found at {}",
            candidate.display()
        );
    }

    let mut entries = std::fs::read_dir(macos_dir)
        .with_context(|| format!("failed to read {}", macos_dir.display()))?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .collect::<Vec<_>>();
    entries.sort();

    entries
        .into_iter()
        .next()
        .with_context(|| format!("no executable files found in {}", macos_dir.display()))
}

fn list_frameworks(frameworks_dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(frameworks_dir) else {
        return Vec::new();
    };
    let mut names = entries
        .filter_map(|entry| entry.ok())
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect::<Vec<_>>();
    names.sort();
    names
}

/// Lightweight, safe XML plist string extractor for top-level `<key>` / `<string>` pairs.
pub(crate) fn parse_xml_plist_strings(xml: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let mut rest = xml;
    let mut current_key: Option<String> = None;

    while let Some(open_idx) = rest.find('<') {
        rest = &rest[open_idx + 1..];
        let Some(close_idx) = rest.find('>') else {
            break;
        };
        let tag = rest[..close_idx].trim();
        rest = &rest[close_idx + 1..];

        if tag == "key" {
            if let Some(end_idx) = rest.find("</key>") {
                current_key = Some(rest[..end_idx].trim().to_string());
                rest = &rest[end_idx + 6..];
            }
        } else if tag == "string" {
            if let Some(end_idx) = rest.find("</string>") {
                if let Some(key) = current_key.take() {
                    map.insert(key, rest[..end_idx].trim().to_string());
                }
                rest = &rest[end_idx + 9..];
            }
        } else if !tag.starts_with('/') && !tag.starts_with('?') && !tag.starts_with('!') {
            // Reset pending key when encountering non-string values (dict, array, etc.)
            current_key = None;
        }
    }

    map
}

#[cfg(test)]
mod tests {
    use super::parse_xml_plist_strings;

    #[test]
    fn extracts_xml_plist_keys() {
        let sample = r#"
        <?xml version="1.0" encoding="UTF-8"?>
        <plist version="1.0">
        <dict>
            <key>CFBundleExecutable</key>
            <string>LocalSend</string>
            <key>CFBundleIdentifier</key>
            <string>org.localsend.localsendApp</string>
            <key>CFBundleShortVersionString</key>
            <string>1.15.0</string>
        </dict>
        </plist>
        "#;
        let parsed = parse_xml_plist_strings(sample);
        assert_eq!(
            parsed.get("CFBundleExecutable").map(String::as_str),
            Some("LocalSend")
        );
        assert_eq!(
            parsed.get("CFBundleIdentifier").map(String::as_str),
            Some("org.localsend.localsendApp")
        );
        assert_eq!(
            parsed.get("CFBundleShortVersionString").map(String::as_str),
            Some("1.15.0")
        );
    }
}
