//! This is the main source code for YAMM (Yet Another Mod Manager).
//!
//! YAMM reads YAML files and downloads
//!
use futures::future;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::env;
use std::error;
use std::fmt;
use std::result::Result;
use tokio::fs;
use tokio::io::AsyncWriteExt;

#[derive(Debug, Clone)]
struct InvalidSourceError;

impl fmt::Display for InvalidSourceError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "Invalid Mod Source")
    }
}

impl error::Error for InvalidSourceError {}

/// Represents a general Mod
#[derive(Debug, Serialize, Deserialize, Clone)]
struct Mod {
    id: String,
    source: String,
}

#[derive(Serialize, Deserialize)]
struct Config {
    mod_loader: String,
    version: String,
    mods: Vec<Mod>,
}

impl fmt::Display for Config {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(
            f,
            "{{ {}, {}, {:?} }}",
            self.mod_loader, self.version, self.mods
        )
    }
}

/// Represents a specific Mod file
#[derive(Debug, Deserialize)]
struct ModFile {
    url: String,
    filename: String,
    primary: bool,
}

impl fmt::Display for ModFile {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{{ {}, {}, {} }}", self.url, self.filename, self.primary)
    }
}

/// Represents a specific Mod version
#[derive(Debug, Deserialize)]
struct ModVersion {
    id: String,
    name: String,
    version_number: String,
    game_versions: Vec<String>,
    loaders: Vec<String>,
    files: Vec<ModFile>,
}

/// Pulls a specific ModVersion from the source specified in mod
async fn pull_mod(
    mod_: &Mod,
    target_version: &str,
) -> Result<Option<ModVersion>, Box<dyn error::Error>> {
    if mod_.source != "modrinth" {
        return Result::Err(InvalidSourceError.into());
    }
    let resp: Vec<ModVersion> = reqwest::get(format!(
        "https://api.modrinth.com/v2/project/{}/version",
        mod_.id
    ))
    .await?
    .json()
    .await?;
    let matching_version = resp
        .into_iter()
        .find(|v| v.game_versions.iter().any(|ver| ver == target_version));
    Result::Ok(matching_version)
}

/// Pulls a specific ModFile from the given source and downloads it. Returns relevant path.
async fn pull_mod_file(
    mod_: &Mod,
    target_version: &str,
) -> Result<Option<String>, Box<dyn error::Error>> {
    if let Ok(Some(version)) = pull_mod(mod_, target_version).await {
        let download_file = version
            .files
            .iter()
            .find(|f| f.primary)
            .or_else(|| version.files.first());

        return Ok(download_file.map(|f| f.url.clone()));
    }

    Ok(None)
}

fn load_yaml(file_path: &str) -> Result<Config, String> {
    let content =
        std::fs::read_to_string(file_path).map_err(|e| format!("Failed to read YAML: {}", e))?;

    let config: Config =
        yaml_serde::from_str(&content).map_err(|e| format!("Invalid YAML format: {}", e))?;

    Ok(config)
}

async fn download_from_url(
    url: &str,
    output_dir: &str,
    filename: &str,
) -> Result<(), Box<dyn error::Error>> {
    let _ = fs::create_dir_all(output_dir).await?;

    let dest_path = std::path::Path::new(output_dir).join(filename);

    let resp = reqwest::get(url).await?;

    if !resp.status().is_success() {
        return Err(format!("HTTP error status: {}", resp.status()).into());
    }

    let mut file = fs::File::create(&dest_path).await?;

    let bytes = resp.bytes().await?;
    file.write_all(&bytes).await?;

    println!("Successfully downloaded to: {}", dest_path.display());

    Result::Ok(())
}

/// Pulls and Saves mods from provided sources.
async fn pull_and_save_mod(
    mod_: &Mod,
    target_version: &str,
    target_platform: &str,
    output_dir: &str,
) -> Result<(), Box<dyn error::Error>> {
    if mod_.source != "modrinth" {
        return Err("Invalid Source".into());
    }

    let id: String = mod_.id.clone();

    let versions: Vec<ModVersion> = reqwest::get(format!(
        "https://api.modrinth.com/v2/project/{}/version",
        id
    ))
    .await?
    .json()
    .await?;

    let matched_version = match versions.into_iter().find(|v| {
        v.game_versions.iter().any(|ver| ver == target_version)
            && v.loaders
                .iter()
                .any(|loader| loader.to_lowercase() == target_platform)
    }) {
        Some(v) => v,
        None => {
            println!("No matching version found for {id}");
            return Result::Ok(());
        }
    };

    let mod_file = matched_version
        .files
        .iter()
        .find(|f| f.primary)
        .or_else(|| matched_version.files.first())
        .ok_or("No files available for this version.")?;

    download_from_url(&mod_file.url, output_dir, &mod_file.filename).await?;
    match find_existing(output_dir, mod_file) {
        Some(s) => delete_file(output_dir, &s).await.unwrap_or(()),
        None => (),
    };

    Result::Ok(())
}

fn get_default_config() -> Config {
    let mut mods: Vec<Mod> = vec![];
    mods.push(Mod {
        id: String::from("fabric-api"),
        source: String::from("modrinth"),
    });
    mods.push(Mod {
        id: String::from("sodium"),
        source: String::from("modrinth"),
    });
    Config {
        mod_loader: String::from("fabric"),
        version: String::from("26.2"),
        mods: mods,
    }
}

fn find_existing(output_dir: &str, modfile: &ModFile) -> Option<String> {
    let re: Regex = match Regex::new(r"^.+-[0-9]") {
        Ok(v) => v,
        _ => return None,
    };
    let file_path: &String = &modfile.filename;

    for entry in std::fs::read_dir(output_dir).ok()? {
        let entry = entry.ok()?;
        let path = entry.path();

        if path.is_file() {
            let filename = path.file_name().expect("bro what").to_str().expect("brooooo");
            if filename == file_path {
                return None
            }
            let matches = match re.find(filename) {
                Some(m) => m,
                None => continue,
            };
            if file_path.len() >= matches.as_str().len() {
                let trunc_file_path = &file_path[..matches.as_str().len() - 3];
                if *trunc_file_path == matches.as_str()[..matches.as_str().len() - 3] {
                    return Some(filename.to_owned());
                }
            }
        }
    }

    // In case we find nothing
    None
}

async fn delete_file(output_dir: &str, file_str: &str) -> std::io::Result<()> {
    let out_path = std::path::Path::new(output_dir);
    let file_path = std::path::Path::new(file_str);
    let full_path = out_path.join(file_path);
    println!("Deleting: {}", full_path.display());
    fs::remove_file(full_path).await.unwrap_or(());
    Ok(())
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = env::args().collect();

    #[cfg(unix)]
    let default_out = format!(
        "{}/.minecraft/mods/",
        std::env::var("HOME").expect("No HOME dir")
    );
    #[cfg(windows)]
    let default_out = format!(
        "{}\\.minecraft\\mods\\",
        std::env::var("APPDATA").expect("No APPDATA dir"));

    if args.len() <= 1 {
        println!("Tool requires at least input argument.");
        return;
    }

    let input = &args[1];
    let output = match args.len() {
        2 => &default_out,
        _ => &args[2],
    };

    let config: Config = get_default_config();

    let new_config: Config = match load_yaml(input) {
        Ok(c) => c,
        Err(_) => {
            println!("Unable to read config, using default.");
            Config { ..config }
        }
    };

    let _ =
        future::try_join_all(new_config.mods.iter().map(|mod_| {
            pull_and_save_mod(&mod_, &new_config.version, &new_config.mod_loader, output)
        }))
        .await
        .unwrap();
}
