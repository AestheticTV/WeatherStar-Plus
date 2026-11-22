//! The per-personality datapacks: `--make-datapacks <folder> [Data.000]` writes one zip per
//! personality and `datapacks.json` (each pack's files, size and SHA-256); `--verify-datapacks
//! <folder>` checks them. The app opens every zip in a datapacks folder at once, so a personality
//! can be added or left out by adding or removing its pack.

use crate::assets::{self, Assets};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::Path;

pub struct PackDef {
    pub file: &'static str,
    pub personality: &'static str,
    /// Folder prefixes (and licence names) the pack holds; empty = the original's own resources.
    pub prefixes: &'static [&'static str],
    /// Other packs it borrows pictures from.
    pub needs: &'static [&'static str],
}

pub const PACKS: &[PackDef] = &[
    PackDef { file: "weatherstar-plus-core.zip", personality: "WeatherSTAR 4000 (the original's Data.000 resources)", prefixes: &[], needs: &[] },
    PackDef { file: "weatherstar-plus-3000.zip", personality: "WeatherSTAR 3000+", prefixes: &["3000/", "licenses/ws3kp", "licenses/Star3000"], needs: &[] },
    PackDef { file: "weatherstar-plus-xl.zip", personality: "WeatherSTAR XL", prefixes: &["xl/", "licenses/weatherstar-xl"], needs: &[] },
    PackDef { file: "weatherstar-plus-intellistar.zip", personality: "IntelliSTAR", prefixes: &["intellistar/", "licenses/intellistar"], needs: &["weatherstar-plus-xl.zip (moon pictures)"] },
    PackDef { file: "weatherstar-plus-weatherscan.zip", personality: "Weatherscan Local", prefixes: &["weatherscan/", "licenses/weatherscan-local"], needs: &[] },
    PackDef { file: "weatherstar-plus-weatherscan2.zip", personality: "Weatherscan v2", prefixes: &["weatherscan2/", "licenses/weatherscan-v2"], needs: &[] },
    PackDef {
        file: "weatherstar-plus-weatherscan1.zip",
        personality: "Weatherscan v1",
        prefixes: &["weatherscan1/", "licenses/weatherscan-v1"],
        needs: &["weatherstar-plus-weatherscan2.zip (the same backgrounds, panels, 2005 icons, fonts and voice)"],
    },
];

fn in_pack(def: &PackDef, name: &str) -> bool {
    if def.prefixes.is_empty() {
        !["3000/", "xl/", "intellistar/", "weatherscan/", "weatherscan1/", "weatherscan2/", "licenses/"].iter().any(|p| name.starts_with(p))
    } else {
        def.prefixes.iter().any(|p| name.starts_with(p))
    }
}

fn sha256_file(path: &Path) -> Result<String, String> {
    let mut f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

fn readme(def: &PackDef) -> String {
    let mut s = format!("WeatherSTAR Plus datapack: {}\r\n\r\n", def.personality);
    if def.prefixes.is_empty() {
        s.push_str(assets::BUNDLE_README);
    } else {
        s.push_str(&format!("Holds the {} pictures, fonts and sounds, under their own file names.\r\n", def.personality));
        s.push_str("Their licence and notes are in licenses/.\r\n");
    }
    for n in def.needs {
        s.push_str(&format!("Also needs: {n}\r\n"));
    }
    s
}

/// Writes every pack into `dir` (made if missing) and the manifest; returns a short report.
pub fn make(dir: &Path, source: Option<&Path>) -> Result<String, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut a = Assets::new(source);
    if !a.loaded() {
        return Err(a.error.unwrap_or_else(|| "no resources found".into()));
    }
    let extra = assets::pack_source_dir();
    let mut rows = Vec::new();
    let mut report = String::new();
    for def in PACKS {
        let out = dir.join(def.file);
        let tmp = dir.join(format!("{}.part", def.file));
        let n = a.write_pack(&tmp, &|name| in_pack(def, name), &readme(def), extra.as_deref())?;
        std::fs::rename(&tmp, &out).map_err(|e| format!("{}: {e}", out.display()))?;
        let bytes = std::fs::metadata(&out).map_err(|e| e.to_string())?.len();
        let sha = sha256_file(&out)?;
        report.push_str(&format!("{:<36} {:>5} files {:>7.1} MB  {}\n", def.file, n, bytes as f64 / 1e6, &sha[..16]));
        rows.push(serde_json::json!({
            "file": def.file, "personality": def.personality, "files": n, "bytes": bytes, "sha256": sha, "needs": def.needs,
        }));
    }
    let manifest = serde_json::json!({
        "name": "WeatherSTAR Plus datapacks",
        "made": chrono::Utc::now().to_rfc3339(),
        "made_by": format!("wsplus {} ({})", env!("CARGO_PKG_VERSION"), if cfg!(debug_assertions) { "debug build" } else { "release build" }),
        "source": a.path.as_ref().map(|p| p.display().to_string()),
        "packs": rows,
    });
    std::fs::write(dir.join("datapacks.json"), serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    Ok(report)
}

/// Checks each pack against the manifest (present, same size and SHA-256, opens as a zip) and that
/// together they hold every resource the app asks for by name; returns the report and whether all passed.
pub fn verify(dir: &Path) -> (String, bool) {
    let mut ok = true;
    let mut report = String::new();
    let manifest: serde_json::Value = match std::fs::read_to_string(dir.join("datapacks.json")).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string())) {
        Ok(m) => m,
        Err(e) => return (format!("datapacks.json: {e}\n"), false),
    };
    for row in manifest["packs"].as_array().cloned().unwrap_or_default() {
        let file = row["file"].as_str().unwrap_or_default();
        let path = dir.join(file);
        let line = match (std::fs::metadata(&path), sha256_file(&path)) {
            (Ok(m), Ok(sha)) => {
                let size_ok = Some(m.len()) == row["bytes"].as_u64();
                let sha_ok = Some(sha.as_str()) == row["sha256"].as_str();
                let zip_ok = std::fs::File::open(&path).ok().and_then(|f| zip::ZipArchive::new(f).ok()).map(|z| z.len()).unwrap_or(0) > 0;
                ok &= size_ok && sha_ok && zip_ok;
                format!("{file:<36} size {}  sha256 {}  zip {}", if size_ok { "ok" } else { "DIFFERS" }, if sha_ok { "ok" } else { "DIFFERS" }, if zip_ok { "ok" } else { "BROKEN" })
            }
            _ => {
                ok = false;
                format!("{file:<36} MISSING")
            }
        };
        report.push_str(&line);
        report.push('\n');
    }
    let mut a = Assets::new(Some(dir));
    let wanted = [
        "fonts/star4000p", "fonts/star4000p-bin", "Layers/banner", "Radar/RadarMapBG_0", "Regional/map0", "DB/Cities",
        "3000/fonts/Star3000", "xl/v2/xlcc", "xl/icons/Sun", "xl/moon/Full", "xl/fonts/AkzidenzGroteskBE-Bold",
        "intellistar/domestic", "intellistar/icons/2007/large/Sun", "intellistar/fonts/Interstate-Bold",
        "weatherscan/skeletons/forecast/current-conditions-skeleton", "weatherscan/icons/32", "weatherscan/fonts/Berthold Akzidenz Grotesk BE Regular",
        "weatherscan2/backgrounds/wxscan_default_bg_new", "weatherscan2/icons2010/large/Sun", "weatherscan2/fonts/Frutiger_Roman",
    ];
    let missing: Vec<&str> = wanted.iter().copied().filter(|n| a.bytes(n).is_none()).collect();
    ok &= missing.is_empty();
    report.push_str(&format!("{} resources across {} packs; sample of {} names: {}\n", a.names().len(), a.zip_paths().len(), wanted.len(), if missing.is_empty() { "all found".to_string() } else { format!("missing {}", missing.join(", ")) }));
    (report, ok)
}
