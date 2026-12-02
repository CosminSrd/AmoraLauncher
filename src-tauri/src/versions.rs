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

pub async fn fetch_minecraft_versions(
    client: &reqwest::Client,
    include_snapshots: bool,
) -> Vec<McVersionEntry> {
    let url = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";

    if let Ok(resp) = client.get(url).send().await {
        if let Ok(manifest) = resp.json::<MojangManifest>().await {
            let filtered: Vec<McVersionEntry> = manifest
                .versions
                .into_iter()
                .filter(|v| include_snapshots || v.version_type == "release")
                .take(60)
                .map(|v| {
                    let rec_java = required_java_for_mc(&v.id);
                    McVersionEntry {
                        id: v.id,
                        version_type: v.version_type,
                        release_time: v.release_time,
                        recommended_java: rec_java,
                    }
                })
                .collect();

            if !filtered.is_empty() {
                return filtered;
            }
        }
    }

    fallback_versions()
}

fn fallback_versions() -> Vec<McVersionEntry> {
    let defaults = [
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

pub async fn search_modrinth_mods(
    client: &reqwest::Client,
    query: &str,
    mc_version: &str,
    loader: &Modloader,
) -> Vec<ModrinthMod> {
    let loader_slug = loader.as_modrinth_loader();
    let facets = format!(
        "[[\"project_type:mod\"],[\"versions:{}\"],[\"categories:{}\"]]",
        mc_version, loader_slug
    );

    let effective_query = if query.trim().is_empty() {
        ""
    } else {
        query.trim()
    };

    let req = client
        .get("https://api.modrinth.com/v2/search")
        .query(&[
            ("query", effective_query),
            ("facets", facets.as_str()),
            ("index", "downloads"),
            ("limit", "18"),
        ]);

    if let Ok(resp) = req.send().await {
        if let Ok(parsed) = resp.json::<ModrinthSearchResponse>().await {
            if !parsed.hits.is_empty() {
                return parsed
                    .hits
                    .into_iter()
                    .map(|hit| {
                        let is_core = CORE_PERF_SLUGS.contains(&hit.slug.as_str());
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
                        }
                    })
                    .collect();
            }
        }
    }

    fallback_optimization_mods()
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
        },
    ]
}
