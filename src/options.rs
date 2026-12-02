use crate::bad;
use std::{ffi::OsString, io, path::PathBuf};
pub struct Options {
    pub input: PathBuf,
    pub output: PathBuf,
    pub factors: [usize; 2],
    pub gray: bool,
    pub min: usize,
    pub threads: usize,
    pub keep_npcs: bool,
    pub weapons: bool,
    pub video: bool,
    pub effects: bool,
    pub map: bool,
    pub inplace: bool,
    pub verbose: bool,
}
impl Options {
    pub fn parse(a: &[OsString]) -> io::Result<Self> {
        if a.len() < 2 {
            return Err(bad("expected INPUT OUTPUT"));
        }
        let mut s = Self {
            input: (&a[0]).into(),
            output: (&a[1]).into(),
            factors: [8; 2],
            gray: false,
            min: 4,
            threads: std::thread::available_parallelism().map_or(1, |n| n.get()),
            keep_npcs: false,
            weapons: false,
            video: false,
            effects: false,
            map: false,
            inplace: false,
            verbose: false,
        };
        let mut it = a[2..].iter();
        while let Some(arg) = it.next() {
            let k = arg.to_string_lossy();
            let mut num = || {
                it.next()
                    .and_then(|v| v.to_str()?.parse::<usize>().ok())
                    .filter(|n| (1..=65535).contains(n))
                    .ok_or_else(|| bad("invalid positive option"))
            };
            match k.as_ref() {
                "--factor" => s.factors[0] = num()?,
                "--npc-factor" => s.factors[1] = num()?,

                "--gray" => s.gray = true,

                "--min-size" => s.min = num()?,
                "--threads" => s.threads = num()?,
                "--process-player" | "--player-factor" | "--npc-gray" | "--player-gray" => {
                    return Err(bad(
                        "Player assets and hair are protected; NPCs retain color.",
                    ))
                }
                "--keep-npcs" => s.keep_npcs = true,
                "--process-weapons" => s.weapons = true,
                "--replace-audio" => {
                    eprintln!("AWC replacement retired: preserving bank and track IDs.")
                }
                "--replace-effects" => s.effects = true,
                "--replace-video" => s.video = true,
                "--remove-map" => s.map = true,
                "--in-place" => s.inplace = true,
                "--verbose" => s.verbose = true,
                _ => return Err(bad(&format!("unknown option {k}"))),
            }
        }
        Ok(s)
    }
}
pub fn hair(path: &str) -> bool {
    path.split(|c: char| !c.is_ascii_alphanumeric()).any(|p| {
        [
            "hair",
            "beard",
            "berd",
            "eyebrow",
            "eyelash",
            "moustache",
            "mustache",
            "ponytail",
            "cornrow",
            "dreadlock",
            "sideburn",
        ]
        .iter()
        .any(|prefix| p.starts_with(prefix))
    })
}
pub fn owner(path: &str) -> usize {
    let parts = path.split(['/', '^']);
    if parts.clone().any(|p| {
        p == "ped.ytd"
            || p == "streamedpeds_players.rpf"
            || p == "playerped.rpf"
            || [
                "mp_m_",
                "mp_f_",
                "mp_fm_",
                "mp_head",
                "ped_shared",
                "player_zero",
                "player_one",
                "player_two",
                "cs_michael",
                "cs_franklin",
                "cs_trevor",
                "ig_michael",
                "ig_franklin",
                "ig_trevor",
            ]
            .iter()
            .any(|s| p.starts_with(s))
            || ["ped_mp_overlay", "ped_sp_overlay", "peds_mp_overlay"]
                .iter()
                .any(|s| p.contains(s))
    }) {
        return 2;
    }
    if parts.clone().any(|p| {
        [
            "a_m_", "a_f_", "a_c_", "cs_", "csb_", "ig_", "s_m_", "s_f_", "u_m_", "u_f_", "g_m_",
            "g_f_", "hc_",
        ]
        .iter()
        .any(|s| p.starts_with(s))
    }) {
        return 1;
    }
    if parts.clone().any(|p| {
        [
            "head_",
            "hair_",
            "uppr_",
            "lowr_",
            "feet_",
            "hand_",
            "accs_",
            "task_",
            "jbib_",
            "berd_",
            "decl_",
            "teef_",
            "p_head",
            "p_eyes",
            "p_ears",
            "p_wrist",
            "p_lwrist",
            "p_rwrist",
            "skin_",
            "body_diff",
            "tattoo_",
            "tat_",
        ]
        .iter()
        .any(|s| p.starts_with(s))
            || ["pedhead", "pedoverlay", "clothing"]
                .iter()
                .any(|s| p.contains(s))
    }) {
        return 2;
    }
    0
}
pub fn water(p: &str) -> bool {
    [
        "waterfog",
        "water_fog",
        "fogwater",
        "/water/",
        "water.y",
        "waterheight",
        "watertile",
        "waterflow",
        "watercaustic",
        "distantwater",
        "oceanfoam",
        "seafoam",
        "/fog/",
        "fogvolume",
        "underwater",
        "wetness",
        "/puddle",
        "puddle_",
        "riverfoam",
        "waves_",
        "_waves",
        "foam_",
        "_foam",
    ]
    .iter()
    .any(|s| p.contains(s))
}
pub fn skip_archive(p: &str) -> bool {
    let n = p.rsplit('/').next().unwrap_or(p);
    matches!(
        n,
        "common.rpf"
            | "update.rpf"
            | "update2.rpf"
            | "anim.rpf"
            | "cuts.rpf"
            | "audio_rel.rpf"
            | "data.rpf"
            | "scaleform_generic.rpf"
            | "scaleform_platform_pc.rpf"
            | "fonts.rpf"
            | "shaders.rpf"
            | "cloths.rpf"
            | "movie.rpf"
            | "web.rpf"
    ) || [
        "patchday1ng/dlc.rpf",
        "patchday2bng/dlc.rpf",
        "mppatchesng/dlc.rpf",
        "mpvinewood/dlc.rpf",
        "mpheist3/dlc.rpf",
    ]
    .iter()
    .any(|s| p == *s || p.ends_with(&format!("/{s}")))
        || [
            "/audio/config/",
            "/audio/sfx/",
            "/anim/",
            "/cutscene/",
            "/scaleform/",
            "/data/lang/",
            "/movies/",
            "/common/data",
            "/levels/gta5/script",
            "script_metadata",
            "/metadata",
            "interiorproxies",
            "_g9ec/",
            "mpg9ec/",
        ]
        .iter()
        .any(|s| p.contains(s))
}
pub fn skip(p: &str, o: &Options) -> bool {
    let c = owner(p);
    (c == 2 || hair(p))
        || (o.keep_npcs && c == 1)
        || water(p)
        || (!o.weapons
            && [
                "/weapon", "weapon_", "weap_", "w_pi_", "w_lr_", "w_sb_", "w_sr_", "w_mg_",
                "w_lmg_", "w_sg_", "w_ar_", "w_ex_", "w_th_", "w_am_", "w_hc_", "w_fl_", "w_rp_",
                "w_snip",
            ]
            .iter()
            .any(|s| p.contains(s)))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn protected_archives_are_exact_and_case_normalized_at_input() {
        for p in [
            "/update/update2.rpf",
            "/dlcpacks/patchday1ng/dlc.rpf",
            "/dlcpacks/mpvinewood/dlc.rpf",
            "/dlcpacks/mpheist3/dlc.rpf",
            "/dlcpacks/patchday2bng/dlc.rpf",
            "/dlcpacks/mppatchesng/dlc.rpf",
            "/mp2025_02_g9ec/dlc.rpf",
        ] {
            assert!(skip_archive(p));
        }
        for p in [
            "/patchday2ng/dlc.rpf",
            "/mppatchesng_extra/dlc.rpf",
            "/mpvinewood_extra/dlc.rpf",
        ] {
            assert!(!skip_archive(p));
        }
        assert_eq!(owner("/componentpeds/s_m_m_business_01/head_diff_000"), 1);
        assert_eq!(owner("/componentpeds/mp_m_freemode_01/head_diff_000"), 2);
    }
}
