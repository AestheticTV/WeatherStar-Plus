//! Flavors: which pages a local forecast shows, rebuilt from the original's
//! narration clip table (era, flavor letters, page code).

use std::collections::BTreeMap;

const CODES: &str = "_90E_A_CC _90E_A_CR _90E_A_LF _90E_B_AL _90E_B_CC _90E_B_CR _90E_B_EF _90E_C_RO _90E_C_CR _90E_C_LF _90E_DFHKM_RF _90E_D_AL _90E_D_CC _90E_D_CR _90E_D_LF _90E_E_CR _90E_E_LF _90E_FH_CR _90E_F_CC _90E_F_LF _90E_HKM_LF _90E_HM_AL _90E_JM_CR _90E_JM_TF _90E_J_AL _90E_J_CC _90E_J_EF _90E_J_LF _90E_J_OL _90E_J_RF _90E_K_CC _90E_K_AL _90E_K_CR _90E_K_EF _90L_D_CC _90L_D_CR _90L_D_LF _90L_D_RF _90L_E_CR _90L_E_EF _90L_E_LF _90L_F_CC _90L_F_CR _90L_F_LF _90L_F_RF _90L_H_AL _90L_H_CR _90L_H_LF _90L_H_RF _90L_JMN_AL _90L_JMN_CR _90L_JMN_RF _90L_JMN_TF _90L_JN_CC _90L_JN_EF _90L_JN_LF _90L_JN_OL _90L_JN_RO _90L_J7_CC _90L_J7_CR _90L_J7_EF _90L_J7_RF _90L_J7_TF _90L_K7_AL _90L_K7_CC _90L_K7_CR _90L_K7_EF _90L_K7_LF _90L_K7_RF _90L_K_AL _90L_K_CC _90L_K_CR _90L_K_EF _90L_K_LF _90L_K_RF _90L_M7_AL _90L_M7_CR _90L_M7_LF _90L_M7_RF _90L_M7_TF _90L_M_LF _90L_JN7_AL _90L_JN7_LF _90L_JN7_OL _90L_JN7_RO _90L_N7_CC _90L_N7_CR _90L_N7_EF _90L_N7_LF2 _90L_N7_RF _90L_N7_RO2 _90L_N7_TF _91_DF_CC _91_D_CR _91_D_LF _91_D_RF _91_D_RF2 _91_E_CR _91_E_EF _91_E_LF _91_F_CR _91_FJ_LF _91_F_RF _91_H_AL _91_H_CR _91_H_LF _91_H_RF _91_J_AL _91_J_CC _91_J_CR _91_J_EF _91_J_OL _91_J_RF _91_J_RO _91_JM_TF _91_K_AL _91_K_CC _91_K_CR _91_KL_EF _91_K_LF _91_K_RF _91_L_CC _91_L_CR _91_L_LF _91_L_RF _91_L12_RF _91_LM8_RF _91_M_AL _91_M12_AL _91_M_CR _91_M_LF _91_M7_RF _91_M8_RF _91_M12_RF _91_M7_TF _91_M8_TF _91_M12_TF _91_N_AL _91_N_CC _91_N_CR _91_N_EF _91_N_EF2 _91_N_LF _91_N_LF2 _91_N_OL _91_N_RF _91_N_RO _91_N_TF _92_DJL_RF _92_D_CC _92_D_CR _92_D_LF _92_D_RF _92_E_CR _92_E_EF _92_E_LF _92_H_AL _92_H_AL2 _92_H_CR _92_H_LF _92_H_RF _92_H_RF2 _92_J_CC _92_JM_AL _92_JM_LF _92_J_EF _92_JKM_LR _92_JM_RO _92_JL_TF _92_JL_TF2 _92_J8_OL _92_K_CC _92_K_EF _92_K_LF _92_KM_RF _92_K8_AL _92_K8_CR _92_K_RO _92_K_RO2 _92_L_CC _92_J8L_CR _92_L_LF _92_L8_EF _92_L8_RF _92_L8_RF2 _92_L8_CR _92_M8_LF _92_M8_RF _92_M8_AL _92_M8_TF _92_M8_CR _92_M_EF _92_M_OL _95_D_CC _95_D_CR _95_D_LU3 _95_K_LR1 _95_K_LU1 _95_K_LU2 _95_K_LU3 _95_M_LR _95_M_LU";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
/// Pages in the order they play: ws4kp's display order (hazards, current conditions,
/// latest observations, travel, regional, local forecast, extended forecast, almanac, radar).
pub enum Seg {
    CurrentConditions,
    LocalUpdate,
    LatestObs,
    Travel,
    RegionalObs,
    RegionalForecast,
    LocalForecast,
    ExtendedForecast,
    Almanac,
    CurrentRadar,
    LocalRadar,
}

impl Seg {
    fn from_code(c: &str) -> Option<Seg> {
        Some(match c {
            "CC" => Seg::CurrentConditions,
            "LU" => Seg::LocalUpdate,
            "OL" => Seg::LatestObs,
            "RO" => Seg::RegionalObs,
            "CR" => Seg::CurrentRadar,
            "LR" => Seg::LocalRadar,
            "RF" => Seg::RegionalForecast,
            "LF" => Seg::LocalForecast,
            "EF" => Seg::ExtendedForecast,
            "AL" => Seg::Almanac,
            "TF" => Seg::Travel,
            _ => return None,
        })
    }

    pub fn title(self) -> &'static str {
        match self {
            Seg::CurrentConditions => "Current Conditions",
            Seg::LocalUpdate => "Local Update",
            Seg::LatestObs => "Latest Observations",
            Seg::RegionalObs => "Regional Observations",
            Seg::CurrentRadar => "Current Radar",
            Seg::LocalRadar => "Local Radar",
            Seg::RegionalForecast => "Regional Forecast",
            Seg::LocalForecast => "Local Forecast",
            Seg::ExtendedForecast => "Extended Forecast",
            Seg::Almanac => "Almanac",
            Seg::Travel => "Travel Forecast",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Flavor {
    pub name: String,
    /// Icon set era used on the pages.
    pub era: String,
    pub segments: Vec<(Seg, String)>,
}

fn era_name(era: &str) -> &'static str {
    match era {
        "90E" => "Early 90",
        "90L" => "Late 90",
        "91" => "91",
        "92" => "92",
        _ => "U95",
    }
}

/// "J8L" -> [J8, L]; "LM8" -> [L8, M8]; "DFHKM" -> [D, F, H, K, M].
fn variants(letters: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut pending: Vec<char> = Vec::new();
    let mut chars = letters.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_ascii_digit() {
            let mut digits = c.to_string();
            while let Some(d) = chars.peek().filter(|d| d.is_ascii_digit()) {
                digits.push(*d);
                chars.next();
            }
            out.extend(pending.drain(..).map(|l| format!("{l}{digits}")));
        } else {
            pending.push(c);
        }
    }
    out.extend(pending.into_iter().map(|l| l.to_string()));
    out
}

pub fn all() -> Vec<Flavor> {
    let mut map: BTreeMap<(String, String), BTreeMap<Seg, String>> = BTreeMap::new();
    for code in CODES.split_whitespace() {
        let parts: Vec<&str> = code.trim_start_matches('_').split('_').collect();
        if parts.len() != 3 {
            continue;
        }
        let seg_code: String = parts[2].chars().filter(|c| c.is_ascii_alphabetic()).collect();
        let Some(seg) = Seg::from_code(&seg_code) else { continue };
        for v in variants(parts[1]) {
            let entry = map.entry((parts[0].to_string(), v)).or_default();
            entry.entry(seg).or_insert_with(|| format!("Audio/{code}"));
        }
    }
    // Dated variants ("92 K8" = 92 K as of 8/92) keep their base flavor's pages
    // and swap in their own narration.
    let keys: Vec<(String, String)> = map.keys().cloned().collect();
    for (era, v) in keys {
        let base: String = v.chars().take_while(|c| c.is_ascii_alphabetic()).collect();
        if base != v {
            if let Some(b) = map.get(&(era.clone(), base)).cloned() {
                let entry = map.get_mut(&(era, v)).unwrap();
                for (seg, clip) in b {
                    entry.entry(seg).or_insert(clip);
                }
            }
        }
    }
    let era_rank = |e: &str| ["90E", "90L", "91", "92", "95"].iter().position(|x| *x == e).unwrap_or(9);
    let mut flavors: Vec<Flavor> = map
        .into_iter()
        .map(|((era, v), segs)| Flavor {
            name: format!("{} {}", era_name(&era), v),
            era,
            segments: segs.into_iter().collect(),
        })
        .collect();
    flavors.sort_by(|a, b| era_rank(&a.era).cmp(&era_rank(&b.era)).then(a.name.cmp(&b.name)));
    flavors
}

pub fn find(name: &str) -> Flavor {
    let all = all();
    all.iter().find(|f| f.name == name).cloned().unwrap_or_else(|| all.iter().find(|f| f.name == "92 D").cloned().unwrap_or(all[0].clone()))
}

#[cfg(test)]
mod tests {
    #[test]
    fn list() {
        for f in super::all() {
            println!("{}: {:?}", f.name, f.segments.iter().map(|s| s.0).collect::<Vec<_>>());
        }
    }
}
