use crate::models::{McVersionEntry, Modloader, ModrinthMod};
use crate::system::required_java_for_mc;
use serde::Deserialize;

#[derive(Deserialize)]
struct MojangManifest {
    versions: Vec<MojangVersionRaw>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MojangVersionRaw {
    id: String,
    #[serde(rename = "type")]
    version_type: String,
    release_time: String,
}

/// Fetches official Mojang Minecraft versions from latest all the way down to `1.8.9` (oldest supported).
pub async fn fetch_minecraft_versions(
    client: &reqwest::Client,
    include_snapshots: bool,
) -> Vec<McVersionEntry> {
    let url = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";

    if let Ok(resp) = client.get(url).send().await {
        if let Ok(manifest) = resp.json::<MojangManifest>().await {
            let mut result = Vec::new();
            for v in manifest.versions {
                if !include_snapshots && v.version_type != "release" {
                    continue;
                }
                let is_oldest_floor = v.id == "1.8.9";
                let rec_java = required_java_for_mc(&v.id);
                result.push(McVersionEntry {
                    id: v.id,
                    version_type: v.version_type,
                    release_time: v.release_time,
                    recommended_java: rec_java,
                });
                if is_oldest_floor {
                    break;
                }
            }

            if !result.is_empty() {
                return result;
            }
        }
    }

    fallback_versions()
}

fn fallback_versions() -> Vec<McVersionEntry> {
    let defaults = [
        ("26.3", "release", "2026-11-18T10:00:00+00:00"),
        ("1.21.4", "release", "2024-12-03T10:12:57+00:00"),
        ("1.21.1", "release", "2024-08-08T12:24:45+00:00"),
        ("1.20.6", "release", "2024-04-29T13:17:04+00:00"),
        ("1.20.4", "release", "2023-12-07T12:56:20+00:00"),
        ("1.20.1", "release", "2023-06-12T13:25:51+00:00"),
        ("1.19.4", "release", "2023-03-14T12:56:18+00:00"),
        ("1.18.2", "release", "2022-02-28T10:42:45+00:00"),
        ("1.16.5", "release", "2021-01-15T16:05:32+00:00"),
        ("1.12.2", "release", "2017-09-18T08:39:46+00:00"),
        ("1.8.9", "release", "2015-12-09T09:24:39+00:00"),
    ];

    defaults
        .into_iter()
        .map(|(id, vtype, rtime)| McVersionEntry {
            id: id.to_string(),
            version_type: vtype.to_string(),
            release_time: rtime.to_string(),
            recommended_java: required_java_for_mc(id),
        })
        .collect()
}

#[derive(Deserialize)]
struct ModrinthSearchResponse {
    hits: Vec<ModrinthHitRaw>,
}

#[derive(Deserialize)]
struct ModrinthHitRaw {
    project_id: String,
    slug: String,
    title: String,
    description: String,
    downloads: u64,
    icon_url: Option<String>,
    categories: Vec<String>,
    author: String,
}

const CORE_PERF_SLUGS: &[&str] = &[
    "sodium",
    "lithium",
    "ferrite-core",
    "entityculling",
    "immediatelyfast",
    "modernfix",
];

pub async fn search_modrinth_projects(
    client: &reqwest::Client,
    query: &str,
    mc_version: &str,
    loader: &Modloader,
    project_type: &str,
    sort_index: Option<&str>,
    offset: Option<u32>,
) -> Vec<ModrinthMod> {
    let ptype = match project_type {
        "shader" => "shader",
        "resourcepack" => "resourcepack",
        _ => "mod",
    };

    let index = match sort_index.unwrap_or("downloads") {
        "relevance" | "follows" | "newest" | "updated" => sort_index.unwrap_or("downloads"),
        _ => "downloads",
    };
    let offset_str = offset.unwrap_or(0).to_string();

    let mut facet_groups: Vec<Vec<String>> = vec![
        vec![format!("project_type:{}", ptype)],
        vec![format!("versions:{}", mc_version)],
    ];
    if ptype == "mod" {
        if let Some(loader_slug) = loader.as_modrinth_loader() {
            facet_groups.push(vec![format!("categories:{}", loader_slug)]);
        }
    }
    let facets = serde_json::to_string(&facet_groups).unwrap_or_else(|_| "[]".to_string());

    let req = client
        .get("https://api.modrinth.com/v2/search")
        .query(&[
            ("query", query.trim()),
            ("facets", facets.as_str()),
            ("index", index),
            ("offset", offset_str.as_str()),
            ("limit", "18"),
        ]);

    if let Ok(resp) = req.send().await {
        if resp.status().is_success() {
            if let Ok(parsed) = resp.json::<ModrinthSearchResponse>().await {
                return parsed
                    .hits
                    .into_iter()
                    .map(|hit| {
                        let is_core = ptype == "mod" && CORE_PERF_SLUGS.contains(&hit.slug.as_str());
                        ModrinthMod {
                            project_id: hit.project_id,
                            slug: hit.slug,
                            title: hit.title,
                            description: hit.description,
                            downloads: hit.downloads,
                            icon_url: hit.icon_url,
                            categories: hit.categories,
                            author: hit.author,
                            recommended_core: is_core,
                            project_type: ptype.to_string(),
                        }
                    })
                    .collect();
            }
        }
    }

    match ptype {
        "shader" => fallback_shaders(),
        "resourcepack" => fallback_resourcepacks(),
        _ => fallback_optimization_mods(),
    }
}

pub fn fallback_shaders() -> Vec<ModrinthMod> {
    vec![
        ModrinthMod {
            project_id: "R6NEzAwj".into(),
            slug: "complementary-unbound".into(),
            title: "Complementary Shaders - Unbound".into(),
            description: "Shaders equilibrados, nítidos y de altísimo rendimiento compatibles con Iris y Oculus.".into(),
            downloads: 29_400_000,
            icon_url: None,
            categories: vec!["iris".into(), "optifine".into()],
            author: "EminGT".into(),
            recommended_core: false,
            project_type: "shader".into(),
        },
        ModrinthMod {
            project_id: "Q1vvjJYV".into(),
            slug: "bsl-shaders".into(),
            title: "BSL Shaders".into(),
            description: "Iluminación cálida, agua realista y sombras suaves muy ligeras.".into(),
            downloads: 24_800_000,
            icon_url: None,
            categories: vec!["iris".into(), "optifine".into()],
            author: "capttatsu".into(),
            recommended_core: false,
            project_type: "shader".into(),
        },
        ModrinthMod {
            project_id: "izsIPI7a".into(),
            slug: "makeup-ultra-fast-shaders".into(),
            title: "MakeUp - Ultra Fast".into(),
            description: "Shaders ultraligeros diseñados específicamente para mantener altos FPS en PCs modestos.".into(),
            downloads: 18_100_000,
            icon_url: None,
            categories: vec!["iris".into(), "optifine".into()],
            author: "XavierFST".into(),
            recommended_core: false,
            project_type: "shader".into(),
        },
    ]
}

pub fn fallback_resourcepacks() -> Vec<ModrinthMod> {
    vec![
        ModrinthMod {
            project_id: "1bokaNcj".into(),
            slug: "fresh-animations".into(),
            title: "Fresh Animations".into(),
            description: "Animaciones fluidas y expresivas para todos los mobs de Minecraft.".into(),
            downloads: 27_900_000,
            icon_url: None,
            categories: vec!["resourcepack".into()],
            author: "FreshLX".into(),
            recommended_core: false,
            project_type: "resourcepack".into(),
        },
        ModrinthMod {
            project_id: "G1hIVOrD".into(),
            slug: "faithful-32x".into(),
            title: "Faithful 32x".into(),
            description: "Texturas clásicas de Minecraft al doble de resolución conservando el estilo original.".into(),
            downloads: 15_600_000,
            icon_url: None,
            categories: vec!["resourcepack".into()],
            author: "FaithfulTeam".into(),
            recommended_core: false,
            project_type: "resourcepack".into(),
        },
    ]
}

pub fn fallback_optimization_mods() -> Vec<ModrinthMod> {
    vec![
        ModrinthMod {
            project_id: "AANobbMI".into(),
            slug: "sodium".into(),
            title: "Sodium".into(),
            description: "Motor de renderizado moderno para Minecraft que duplica o triplica los FPS reduciendo micro-cortes.".into(),
            downloads: 48_500_000,
            icon_url: None,
            categories: vec!["optimization".into(), "fabric".into(), "neoforge".into()],
            author: "jellysquid3".into(),
            recommended_core: true,
            project_type: "mod".into(),
        },
        ModrinthMod {
            project_id: "gvQqBUqZ".into(),
            slug: "lithium".into(),
            title: "Lithium".into(),
            description: "Optimización profunda de físicas, IA de mobs y ticks de mundo sin alterar mecánicas vanilla.".into(),
            downloads: 36_200_000,
            icon_url: None,
            categories: vec!["optimization".into(), "fabric".into(), "neoforge".into()],
            author: "jellysquid3".into(),
            recommended_core: true,
            project_type: "mod".into(),
        },
        ModrinthMod {
            project_id: "uXXizFIs".into(),
            slug: "ferrite-core".into(),
            title: "FerriteCore".into(),
            description: "Reduce drásticamente el consumo de memoria RAM de modelos de bloques y estados (~45% menos RAM).".into(),
            downloads: 41_900_000,
            icon_url: None,
            categories: vec!["optimization".into(), "fabric".into(), "forge".into(), "neoforge".into()],
            author: "malte0811".into(),
            recommended_core: true,
            project_type: "mod".into(),
        },
        ModrinthMod {
            project_id: "5ZwdcRci".into(),
            slug: "immediatelyfast".into(),
            title: "ImmediatelyFast".into(),
            description: "Acelera todo el renderizado en modo inmediato del cliente (entidades, HUD, textos y partículas).".into(),
            downloads: 22_400_000,
            icon_url: None,
            categories: vec!["optimization".into(), "fabric".into(), "neoforge".into()],
            author: "RK_01".into(),
            recommended_core: true,
            project_type: "mod".into(),
        },
        ModrinthMod {
            project_id: "NNAgCjsB".into(),
            slug: "entityculling".into(),
            title: "EntityCulling".into(),
            description: "Usa raytracing asíncrono para no renderizar entidades ni cofres ocultos detrás de paredes.".into(),
            downloads: 31_800_000,
            icon_url: None,
            categories: vec!["optimization".into(), "fabric".into(), "forge".into(), "neoforge".into()],
            author: "tr7zw".into(),
            recommended_core: true,
            project_type: "mod".into(),
        },
        ModrinthMod {
            project_id: "YL57xq9U".into(),
            slug: "iris".into(),
            title: "Iris Shaders".into(),
            description: "Soporte moderno y ultraligero de shaders compatible directamente con Sodium.".into(),
            downloads: 38_100_000,
            icon_url: None,
            categories: vec!["iris".into(), "shaders".into(), "optimization".into()],
            author: "coderbot".into(),
            recommended_core: false,
            project_type: "mod".into(),
        },
    ]
}
