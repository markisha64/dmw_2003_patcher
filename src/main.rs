use blake3::Hash;
use clap::Parser;
use std::path::PathBuf;
use tokio::{
    fs::{create_dir_all, read_to_string, write},
    io::AsyncReadExt as _,
    runtime::Runtime,
};

use dioxus::{
    desktop::{
        Config, WindowBuilder,
        wry::dpi::{PhysicalSize, Size},
    },
    prelude::*,
};

use crate::{
    json::Preset,
    patch::{apply_patch, get_patches},
};

mod checkbox;
mod json;
mod mkpsxiso;
mod patch;

#[derive(Clone, Copy)]
enum ChecksumStatus {
    DigimonWorld2003,
    DigimonWorld3US,
    DigimonWorld3J,
    Unknown,
    Checking,
}

const BG: Asset = asset!(
    "assets/bg.png",
    AssetOptions::builder().with_hash_suffix(false)
);

#[derive(Clone)]
pub struct InfoState {
    pub info: Option<String>,
}

const MAX_ROM_NAME: usize = 25;

fn app() -> Element {
    let _ = format!("{}", BG);
    use_context_provider(|| Signal::new(Preset::default()));
    use_context_provider(|| Signal::new(InfoState { info: None }));
    use_context_provider(|| Signal::new(Args::default()));

    let mut checksum_state = use_signal(|| ChecksumStatus::Checking);
    let mut preset_state = use_context::<Signal<Preset>>();
    let mut info_state = use_context::<Signal<InfoState>>();
    let mut args_state = use_context::<Signal<Args>>();

    let checksum = checksum_state();
    let preset = preset_state();
    let args = args_state();

    let file_name_cl: String = match &args.source_bin {
        Some(file) => {
            let string = String::from(
                file.file_name()
                    .context("failed to get file_name")?
                    .to_str()
                    .context("failed to convert to &str")?,
            );

            if string.len() > MAX_ROM_NAME {
                format!(
                    "{}...",
                    string
                        .chars()
                        .by_ref()
                        .take(MAX_ROM_NAME)
                        .collect::<String>()
                )
            } else {
                string
            }
        }
        None => String::from("Rom File"),
    };

    let checksum_status = args.source_bin.as_ref().map(|_| match checksum {
        ChecksumStatus::DigimonWorld2003 => (
            "✓ Digimon World 2003",
            "lawngreen",
            "Perfect ROM For Patching",
        ),
        ChecksumStatus::DigimonWorld3US => (
            "x Digimon World 3 (US)",
            "red",
            "The Patches Won't Work With This ROM",
        ),
        ChecksumStatus::DigimonWorld3J => (
            "x Digimon World 3 (Japan)",
            "red",
            "The Patches Won't Work With This ROM",
        ),
        ChecksumStatus::Unknown => (
            "⚠ Unknown Checksum",
            "yellow",
            "Unknown ROM, Proceed With Caution",
        ),
        ChecksumStatus::Checking => (
            "⚠ Verifying Checksum",
            "yellow",
            "Generating Checksum To Verify ROM",
        ),
    });

    rsx! {
        div {
            document::Stylesheet { href: asset!("../assets/style.css") }
            div { class: "inline",
                div { class: "center",
                    label { class: "file-upload", r#for: "file-upload", "{file_name_cl}" }
                    input {
                        id: "file-upload",
                        r#type: "file",
                        accept: ".bin",
                        onchange: move |x: Event<FormData>| {
                            if let Some(file) = &x.files().first() {
                                let fpath = file.path();
                                args_state.write().source_bin = Some(fpath.clone());
                                checksum_state.set(ChecksumStatus::Checking);
                                spawn(async move {
                                    let hash_r: Result<Hash, anyhow::Error> = async move {
                                        let mut file = tokio::fs::File::open(fpath).await?;
                                        let mut hasher = blake3::Hasher::new();
                                        let mut buffer = vec![0u8; 32 * 512];
                                        loop {
                                            let n = file.read(&mut buffer).await?;
                                            if n == 0 {
                                                break;
                                            }
                                            hasher.update(&buffer[..n]);
                                        }
                                        Ok(hasher.finalize())
                                    }
                                        .await;

                                    match hash_r {
                                        Ok(hash) => {
                                            checksum_state
                                                .set(
                                                    match hash.to_string().as_str() {
                                                        "e87062e5408447c77033feb8b8393c9b02e407e71aa0c9bb56b3339f6e47571e" => {
                                                            ChecksumStatus::DigimonWorld2003
                                                        }
                                                        "4838e14a32313e5b59ce613f9a9d72a8de762bec2dcdb46f085620283656b79f" => {
                                                            ChecksumStatus::DigimonWorld3US
                                                        }
                                                        "2e95551f709dfe8b3ac9bd245a4fb5dd036ed73baaa431f91ce03c119719a2e8" => {
                                                            ChecksumStatus::DigimonWorld3J
                                                        }
                                                        _ => ChecksumStatus::Unknown,
                                                    },
                                                );
                                        }
                                        Err(e) => {
                                            info_state
                                                .set(InfoState {
                                                    info: Some(e.to_string()),
                                                });
                                        }
                                    }
                                });
                            }
                        },
                    }
                    div { class: "segment tooltip",
                        if let Some((string, color, tooltip)) = checksum_status {
                            div { style: "color: {color};",
                                div { class: "tooltiptext", "{tooltip}" }
                                "{string}"
                            }
                        } else {
                            div { style: "color: yellow;", "Checksum Check" }
                        }
                    }
                    patch::patch {}
                    div {
                        label { r#for: "filename", "Filename" }
                        input {
                            r#type: "text",
                            id: "filename",
                            value: args.filename.clone().unwrap_or("default".to_string()),
                            onchange: move |x| {
                                args_state.write().filename = Some(x.value());
                            },
                        }
                    }
                }
            }
        }
        div { class: "left",
            div { class: "column",
                div { class: "segment",
                    div { "Quality Of Life" }
                    div { class: "left",
                        checkbox::checkbox {
                            label: "NTSC",
                            tooltip: "Makes The Game Run At 60fps NTSC",
                            id: "ntsc_checkbox",
                            checked: preset.ntsc,
                            disabled: false,
                            onchange: move |x: bool| {
                                preset_state.write().ntsc = x;
                            },
                        }
                    }
                    div { class: "left",
                        checkbox::checkbox {
                            label: "Fast Admin Center",
                            tooltip: "Skips The Staff Pass Quest",
                            id: "fast_admin_center_checkbox",
                            checked: preset.fast_admin_center,
                            disabled: false,
                            onchange: move |x: bool| {
                                preset_state.write().fast_admin_center = x;
                            },
                        }
                    }
                    div { class: "left",
                        checkbox::checkbox {
                            label: "Fast Baronmon",
                            tooltip: "TNT Chip Baronmon Appears Right After Admin Center",
                            id: "fast_baronmon_checkbox",
                            checked: preset.fast_baronmon,
                            disabled: false,
                            onchange: move |x: bool| {
                                preset_state.write().fast_baronmon = x;
                            },
                        }
                    }
                    div { class: "left",
                        checkbox::checkbox {
                            label: "Fast Sepikmon",
                            tooltip: "Skips The Sepikmon Quest, Just Go Back To Jungle Grave",
                            id: "fast_sepikmon_checkbox",
                            checked: preset.fast_sepikmon,
                            disabled: false,
                            onchange: move |x: bool| {
                                preset_state.write().fast_sepikmon = x;
                            },
                        }
                    }
                    div { class: "left",
                        checkbox::checkbox {
                            label: "Fast Start",
                            tooltip: "Skips Most Of The Starting Cutscenes",
                            id: "fast_start_checkbox",
                            checked: preset.fast_start,
                            disabled: false,
                            onchange: move |x: bool| {
                                preset_state.write().fast_start = x;
                            },
                        }
                    }
                    div { class: "left",
                        checkbox::checkbox {
                            label: "Folder Bag Cutscene Skip",
                            tooltip: "Skips The Folder Bag Cutscene (Still Need To Talk To Divermon)",
                            id: "folder_bag_cutscene_skip_checkbox",
                            checked: preset.folder_bag_cutscene_skip,
                            disabled: false,
                            onchange: move |x: bool| {
                                preset_state.write().folder_bag_cutscene_skip = x;
                            },
                        }
                    }
                    div { class: "left",
                        checkbox::checkbox {
                            label: "Post Game Unlock",
                            tooltip: "No Longer Need To Get Legendary Weapons To Finish Post Game",
                            id: "post_game_unlock_checkbox",
                            checked: preset.post_game_unlock,
                            disabled: false,
                            onchange: move |x: bool| {
                                preset_state.write().post_game_unlock = x;
                            },
                        }
                    }
                    div { class: "left",
                        checkbox::checkbox {
                            label: "Fast Text",
                            tooltip: "Inbuilt Turbo For Textboxes (Not Recommended)",
                            id: "fast_text_checkbox",
                            checked: preset.fast_text,
                            disabled: false,
                            onchange: move |x: bool| {
                                preset_state.write().fast_text = x;
                            },
                        }
                    }
                    div { class: "left",
                        checkbox::checkbox {
                            label: "Fixed Fields",
                            tooltip: "Fixes Bugged Field Moves",
                            id: "fixed_fields_checkbox",
                            checked: preset.fixed_fields,
                            disabled: false,
                            onchange: move |x: bool| {
                                preset_state.write().fixed_fields = x;
                            },
                        }
                    }
                    div { class: "left",
                        checkbox::checkbox {
                            label: "Improved Hp Proxy",
                            tooltip: "Instead Of Reducing Damage By 10/20, Decreases It By 10%/20%",
                            id: "improved_hp_proxy_checkbox",
                            checked: preset.improved_hp_proxy,
                            disabled: false,
                            onchange: move |x: bool| {
                                preset_state.write().improved_hp_proxy = x;
                            },
                        }
                    }
                    div { class: "left",
                        checkbox::checkbox {
                            label: "Uncapped DV EXP",
                            tooltip: "You're Usually Limited To 1 Digivolution Level Up Per Battle, Removes This Cap",
                            id: "uncapped_dv_exp_checkbox",
                            checked: preset.uncapped_dv_exp,
                            disabled: false,
                            onchange: move |x: bool| {
                                preset_state.write().uncapped_dv_exp = x;
                            },
                        }
                    }
                    div { class: "left",
                        checkbox::checkbox {
                            label: "Fast Travel",
                            tooltip: "Adds Fast Travel To The Game, Press X On The Map To Select It, Press Square To Change Server",
                            id: "fast_start_checkbox",
                            checked: preset.fast_travel,
                            disabled: false,
                            onchange: move |x: bool| {
                                preset_state.write().fast_travel = x;
                            },
                        }
                    }
                    div { class: "left",
                        checkbox::checkbox {
                            label: "Fast Battle",
                            tooltip: "Skips Some Battle Textboxes",
                            id: "fast_battle_checkbox",
                            checked: preset.fast_battle,
                            disabled: false,
                            onchange: move |x: bool| {
                                preset_state.write().fast_battle = x;
                            },
                        }
                    }
                    div { class: "left",
                        checkbox::checkbox {
                            label: "Quest Log",
                            tooltip: "Displays The Current Objective In The Pause Menu",
                            id: "quest_log_checkbox",
                            checked: preset.quest_log,
                            disabled: false,
                            onchange: move |x: bool| {
                                preset_state.write().quest_log = x;
                            },
                        }
                    }
                }
            }
            div { class: "column",
                div { class: "segment",
                    div { "Ironmon" }
                    div { class: "left",
                        checkbox::checkbox {
                            label: "Card Battle Disable",
                            tooltip: "You Can No Longer Do Card Battles",
                            id: "card_battle_disable_checkbox",
                            checked: preset.card_battle_disable,
                            disabled: false,
                            onchange: move |x: bool| {
                                preset_state.write().card_battle_disable = x;
                            },
                        }
                    }
                    div { class: "left",
                        checkbox::checkbox {
                            label: "No Counter Crest",
                            tooltip: "Removes Counter Crest From Drops",
                            id: "no_counter_crest_checkbox",
                            checked: preset.no_counter_crest,
                            disabled: false,
                            onchange: move |x: bool| {
                                preset_state.write().no_counter_crest = x;
                            },
                        }
                    }
                    div { class: "left",
                        checkbox::checkbox {
                            label: "No Running Away",
                            tooltip: "Neither You Or Enemy Digimon Can Run Away",
                            id: "no_running_away_checkbox",
                            checked: preset.no_running_away,
                            disabled: false,
                            onchange: move |x: bool| {
                                preset_state.write().no_running_away = x;
                            },
                        }
                    }
                    div { class: "left",
                        checkbox::checkbox {
                            label: "Forced Encounter Disable",
                            tooltip: "Disables Forced Encounters (Like East Wire Forest Kuwagamon)",
                            id: "forced_encounter_disable_checkbox",
                            checked: preset.forced_encounter_disable,
                            disabled: false,
                            onchange: move |x: bool| {
                                preset_state.write().forced_encounter_disable = x;
                            },
                        }
                    }
                    div { class: "left",
                        checkbox::checkbox {
                            label: "Random Encounter Disable",
                            tooltip: "Disables Random Encounters",
                            id: "random_encounter_disable_checkbox",
                            checked: preset.random_encounter_disable,
                            disabled: false,
                            onchange: move |x: bool| {
                                preset_state.write().random_encounter_disable = x;
                            },
                        }
                    }
                    div { class: "left",
                        checkbox::checkbox {
                            label: "Disable Fishing And Kicking",
                            tooltip: "You Can No Longer Fish Or Kick Trees",
                            id: "disable_fishing_kicking_checkbox",
                            checked: preset.disable_fishing_kicking,
                            disabled: false,
                            onchange: move |x: bool| {
                                preset_state.write().disable_fishing_kicking = x;
                            },
                        }
                    }
                }
                div { class: "segment",
                    div { "Other" }
                    div { class: "left",
                        checkbox::checkbox {
                            label: "Japanese",
                            tooltip: "Set language to Japanese",
                            id: "japanese",
                            checked: preset.japanese,
                            disabled: false,
                            onchange: move |x: bool| {
                                preset_state.write().japanese = x;
                            },
                        }
                    }
                }
                div { class: "segment",
                    div { "Archipelago" }
                    div { class: "left",
                        checkbox::checkbox {
                            label: "Disable Script Items",
                            tooltip: "Scripts No Longer Give Items And Bits",
                            id: "disable_script_items_checkbox",
                            checked: preset.disable_script_items,
                            disabled: false,
                            onchange: move |x: bool| {
                                preset_state.write().disable_script_items = x;
                            },
                        }
                    }
                    div { class: "left",
                        checkbox::checkbox {
                            label: "DRI Unlock",
                            tooltip: "Let's you fight DDNA Ultimates even if you have rookie unlocked",
                            id: "dri_unlock",
                            checked: preset.dri_unlock,
                            disabled: false,
                            onchange: move |x: bool| {
                                preset_state.write().dri_unlock = x;
                            },
                        }
                    }
                    div { class: "left",
                        checkbox::checkbox {
                            label: "Archipelago Sepik Mask",
                            tooltip: "Sepik Mask Behavior For Archipelago",
                            id: "ap_sepik_mask_checkbox",
                            checked: preset.ap_sepik_mask,
                            disabled: false,
                            onchange: move |x: bool| {
                                preset_state.write().ap_sepik_mask = x;
                            },
                        }
                    }
                    div { class: "left",
                        checkbox::checkbox {
                            label: "Archipelago Keith",
                            tooltip: "Keith Unlock Behavior For Archipelago",
                            id: "ap_keith_checkbox",
                            checked: preset.ap_keith,
                            disabled: false,
                            onchange: move |x: bool| {
                                preset_state.write().ap_keith = x;
                            },
                        }
                    }
                }
            }
            div { class: "column",
                div { class: "segment column",
                    div { "Preset" }
                    div { class: "segment",
                        label { r#for: "default", "Default" }
                        input {
                            r#type: "button",
                            id: "default",
                            onclick: move |_| {
                                let preset = Preset::default();
                                args_state.write().filename = Some(preset.name.clone());
                                preset_state.set(preset);
                            },
                        }
                    }
                    div { class: "segment",
                        label { r#for: "ironmon", "Ironmon" }
                        input {
                            r#type: "button",
                            id: "ironmon",
                            onclick: move |_| {
                                let preset = Preset::ironmon();
                                args_state.write().filename = Some(preset.name.clone());
                                preset_state.set(preset);
                            },
                        }
                    }
                    div { class: "segment",
                        label { r#for: "archipelago", "Archipelago" }
                        input {
                            r#type: "button",
                            id: "archipelago",
                            onclick: move |_| {
                                let preset = Preset::archipelago();
                                args_state.write().filename = Some(preset.name.clone());
                                preset_state.set(preset);
                            },
                        }
                    }
                    div { class: "segment",
                        label { r#for: "import", "Import Preset" }
                        input {
                            id: "import",
                            r#type: "file",
                            accept: ".json",
                            onchange: move |x: Event<FormData>| {
                                if let Some(file) = x.files().first() {
                                    let fpath = file.path();
                                    spawn(async move {
                                        let task: Result<(), anyhow::Error> = async move {
                                            let raw_file = read_to_string(fpath).await?;

                                            let preset = serde_json::from_str::<Preset>(raw_file.as_str())?;
                                            args_state.write().filename = Some(preset.name.clone());
                                            preset_state.set(preset);

                                            Ok(())
                                        }
                                            .await;

                                        if let Err(e) = task {
                                            info_state
                                                .set(InfoState {
                                                    info: Some(e.to_string()),
                                                });
                                        }
                                    });
                                }
                            },
                        }
                    }
                    div { class: "segment",
                        label { r#for: "export", "Export Preset" }
                        input {
                            r#type: "button",
                            id: "export",
                            onclick: move |_| {
                                to_owned![preset, args];

                                preset.name = args.filename.unwrap_or("default".to_string());

                                async move {
                                    let task: Result<(), anyhow::Error> = async move {
                                        write("preset.json", serde_json::to_string_pretty(&preset)?).await?;
                                        Ok(())
                                    }

                                        .await;
                                    if let Err(e) = task {
                                        info_state
                                            .set(InfoState {
                                                info: Some(e.to_string()),
                                            });
                                    }
                                }
                            },
                        }
                    }
                }
            }
        }
    }
}

#[derive(Parser, Clone)]
struct Args {
    /// rom path
    source_bin: Option<PathBuf>,
    #[clap(long)]
    preset: Option<PathBuf>,
    #[clap(long)]
    filename: Option<String>,
}

impl Default for Args {
    fn default() -> Self {
        Self {
            source_bin: None,
            preset: None,
            filename: Some("default".to_string()),
        }
    }
}

async fn patch_cli(preset: &Preset, file_path: &PathBuf, filename: String) -> anyhow::Result<()> {
    mkpsxiso::extract(&file_path).await?;

    let rom_name = file_path
        .file_name()
        .context("Failed file name get")?
        .to_str()
        .context("Failed to_str conversion")?;

    let (sector_offsets, file_sizes) = mkpsxiso::read_sector_table(rom_name).await?;

    for (cond, patch) in get_patches(&preset) {
        if cond {
            apply_patch(&patch, rom_name).await?;
        }
    }

    create_dir_all(format!("patched/{}/{}", rom_name, filename)).await?;

    mkpsxiso::fix_lba(rom_name, &sector_offsets, &file_sizes).await?;
    mkpsxiso::build(&rom_name, filename).await?;

    Ok(())
}

fn main() -> anyhow::Result<()> {
    let args = Args::parse();

    let rt = Runtime::new()?;

    if let Some(file_path) = args.source_bin {
        let mut preset = Preset::default();

        if let Some(preset_path) = args.preset {
            let raw_file = std::fs::read_to_string(preset_path)?;

            preset = serde_json::from_str(raw_file.as_str())?;
        }

        let filename = args.filename.unwrap_or("default".to_string());

        rt.block_on(patch_cli(&preset, &file_path, filename))?;
    } else {
        LaunchBuilder::desktop()
            .with_cfg(
                Config::default().with_window(
                    WindowBuilder::new()
                        .with_resizable(true)
                        .with_inner_size(Size::Physical(PhysicalSize {
                            width: 800,
                            height: 800,
                        })),
                ),
            )
            .launch(app);
    }

    Ok(())
}
