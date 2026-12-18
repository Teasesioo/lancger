#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Instance {
    pub id: String,
    pub name: String,
    pub version: String,
    pub loader: String,
    pub ram_mb: u32,
    pub mods: Vec<String>,
    pub last_played: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JavaRuntime {
    pub major: u32,
    pub path: String,
}

fn data_dir() -> PathBuf {
    let base = dirs::data_dir().unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("koch-launcher");
    let _ = fs::create_dir_all(&dir);
    dir
}

fn instances_file() -> PathBuf {
    data_dir().join("instances.json")
}

pub fn recommended_java(version: &str) -> u32 {
    if version.starts_with("26.") {
        25
    } else if version.starts_with("1.21") || version == "1.20.5" || version == "1.20.6" {
        21
    } else if version.starts_with("1.18") || version.starts_with("1.19") || version.starts_with("1.20") {
        17
    } else if version.starts_with("1.17") {
        16
    } else {
        8
    }
}

#[tauri::command]
fn list_instances() -> Vec<Instance> {
    let path = instances_file();
    if let Ok(content) = fs::read_to_string(path) {
        if let Ok(items) = serde_json::from_str::<Vec<Instance>>(&content) {
            return items;
        }
    }
    vec![
        Instance {
            id: "inst-263".into(),
            name: "Vanilla+ 26.3".into(),
            version: "26.3".into(),
            loader: "fabric".into(),
            ram_mb: 6144,
            mods: vec!["Sodium".into(), "Iris Shaders".into(), "Fabric API".into()],
            last_played: "Сегодня".into(),
        },
        Instance {
            id: "inst-12111".into(),
            name: "Survival Co-op".into(),
            version: "1.21.11".into(),
            loader: "neoforge".into(),
            ram_mb: 4096,
            mods: vec!["Lithium".into(), "e4mc".into()],
            last_played: "Вчера".into(),
        },
    ]
}

#[tauri::command]
fn save_instances(instances: Vec<Instance>) -> Result<(), String> {
    let json = serde_json::to_string_pretty(&instances).map_err(|e| e.to_string())?;
    fs::write(instances_file(), json).map_err(|e| e.to_string())
}

#[tauri::command]
async fn fetch_modrinth_search(
    query: String,
    project_type: String,
    version: Option<String>,
    index: Option<String>,
) -> Result<serde_json::Value, String> {
    let mut facets: Vec<Vec<String>> = vec![vec![format!("project_type:{project_type}")]];
    if let Some(v) = version {
        if !v.trim().is_empty() {
            facets.push(vec![format!("versions:{v}")]);
        }
    }
    let facets_json = serde_json::to_string(&facets).map_err(|e| e.to_string())?;
    let client = reqwest::Client::builder()
        .user_agent("koch-launcher/0.1.0 (https://example.invalid)")
        .build()
        .map_err(|e| e.to_string())?;

    let resp = client
        .get("https://api.modrinth.com/v2/search")
        .query(&[
            ("query", query.as_str()),
            ("limit", "20"),
            ("index", index.as_deref().unwrap_or("relevance")),
            ("facets", facets_json.as_str()),
        ])
        .send()
        .await
        .map_err(|e| e.to_string())?;

    resp.json::<serde_json::Value>()
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn fetch_supported_versions() -> Result<Vec<String>, String> {
    let url = "https://launchermeta.mojang.com/mc/game/version_manifest_v2.json";
    let body: serde_json::Value = reqwest::get(url)
        .await
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;

    let versions = body["versions"]
        .as_array()
        .ok_or("Invalid manifest format")?
        .iter()
        .filter_map(|v| {
            let id = v["id"].as_str()?;
            let kind = v["type"].as_str()?;
            if kind == "release" {
                Some(id.to_string())
            } else {
                None
            }
        })
        .collect();
    Ok(versions)
}

#[tauri::command]
fn detect_java_runtimes() -> Vec<JavaRuntime> {
    let mut found = Vec::new();
    if let Ok(output) = Command::new("java").arg("-version").output() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let major = if stderr.contains("\"25") {
            25
        } else if stderr.contains("\"21") {
            21
        } else if stderr.contains("\"17") {
            17
        } else {
            0
        };
        found.push(JavaRuntime {
            major,
            path: "java".into(),
        });
    }
    found
}

#[tauri::command]
fn launch_instance(app: tauri::AppHandle, instance: Instance, nickname: String) -> Result<String, String> {
    use tauri::Manager;
    let java_ver = recommended_java(&instance.version);
    let inst_dir = data_dir().join("instances").join(&instance.id);
    let mods_dir = inst_dir.join("mods");
    fs::create_dir_all(&mods_dir).map_err(|e| e.to_string())?;

    // Auto-install bundled koch-badge.jar for Fabric instances
    if instance.loader.eq_ignore_ascii_case("fabric") {
        if let Ok(res_dir) = app.path().resource_dir() {
            let bundled = res_dir.join("resources").join("koch-badge.jar");
            if bundled.exists() {
                let _ = fs::copy(bundled, mods_dir.join("koch-badge.jar"));
            }
        }
    }

    // Placeholder command demonstrating how koch-core prepares JVM arguments.
    // To launch a real client, download the version JSON, libraries, assets and loader jar
    // into `inst_dir` and invoke the corresponding Java runtime with `net.minecraft.client.main.Main`.
    Ok(format!(
        "Готов запуск '{}' (MC {} / {} / Java {} / {} MB / игрок: {}) -> {}",
        instance.name,
        instance.version,
        instance.loader,
        java_ver,
        instance.ram_mb,
        nickname,
        inst_dir.display()
    ))
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            list_instances,
            save_instances,
            fetch_modrinth_search,
            fetch_supported_versions,
            detect_java_runtimes,
            launch_instance
        ])
        .run(tauri::generate_context!())
        .expect("error while running koch launcher");
}
