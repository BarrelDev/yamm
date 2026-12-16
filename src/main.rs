/// main.rs
///
/// This is the main source code for YAMM (Yet Another Mod Manager). 
/// 
use serde::{Deserialize, Serialize};
use tokio::io::AsyncWriteExt;
use std::result::Result;
use std::fmt;
use std::error;
use tokio::fs;
use futures::future;

#[derive(Debug, Clone)]
struct InvalidSourceError;

impl fmt::Display for InvalidSourceError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "Invalid Mod Source")
    }
}

impl error::Error for InvalidSourceError {}

// @brief Represents a general Mod
#[derive(Debug, Serialize, Deserialize, Clone)]
struct Mod {
    id: String,
    source: String
}

#[derive(Serialize, Deserialize)]
struct Config {
    mod_loader: String,
    version: String,
    mods: Vec<Mod>
}

impl fmt::Display for Config {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{{ {}, {}, {:?} }}", self.mod_loader, self.version, self.mods)
    }
}

/// Represents a specific Mod file
#[derive(Debug, Deserialize)]
struct ModFile {
    url: String,
    filename: String,
    primary: bool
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
async fn pull_mod(mod_: &Mod, target_version: &str) -> Result<Option<ModVersion>, Box<dyn error::Error>> {
    if mod_.source != "modrinth" {
        return Result::Err(InvalidSourceError.into());
    }
    let resp: Vec<ModVersion> = reqwest::get(format!("https://api.modrinth.com/v2/project/{}/version", mod_.id))
        .await?
        .json()
        .await?;
    let matching_version = resp.into_iter().find(|v| {
        v.game_versions.iter().any(|ver| ver == target_version)
    });
    Result::Ok(matching_version)
}

/// Pulls a specific ModFile from the given source and downloads it. Returns relevant path.
async fn pull_mod_file(mod_: &Mod, target_version: &str) -> Result<Option<String>, Box<dyn error::Error>> {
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
    let content = std::fs::read_to_string(file_path)
        .map_err(|e| format!("Failed to read YAML: {}", e))?;

    let config: Config = yaml_serde::from_str(&content)
        .map_err(|e| format!("Invalid YAML format: {}", e))?;

    println!("config bro: {}", config);

    Ok(config)
}

async fn download_from_url(url: &str, output_dir: &str, filename: &str) -> Result<(), Box<dyn error::Error>> {
    let _ = fs::create_dir_all(output_dir).await?;

    let dest_path = std::path::Path::new(output_dir).join(filename);

    let resp = reqwest::get(url).await?;

    if !resp.status().is_success() {
        return Err(format!("HTTP error status: {}", resp.status()).into());
    }

    let mut file = fs::File::create(&dest_path).await?;

    let bytes = resp.bytes().await?;
    file.write_all(&bytes).await?;

    println!("Successfully downloaded to: {:?}", dest_path);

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

    let versions: Vec<ModVersion> = reqwest::get(format!(
        "https://api.modrinth.com/v2/project/{}/version",
        mod_.id
    ))
    .await?
    .json()
    .await?;

    let matched_version = versions
    .into_iter()
    .find(|v| {
        v.game_versions.iter().any(|ver| ver == target_version) &&
        v.loaders.iter().any(|loader| loader.to_lowercase() == target_platform)
    })
    .ok_or("No matching version found")?;

    let mod_file = matched_version
        .files
        .iter()
        .find(|f| f.primary)
        .or_else(|| matched_version.files.first())
        .ok_or("No files available for this version.")?;

    download_from_url(&mod_file.url, output_dir, &mod_file.filename).await?;

    Result::Ok(())
}

#[tokio::main]
async fn main() {
    println!("YAMM Test");
    let mut mods: Vec<Mod> = vec![];
    mods.push(Mod{
        id: String::from("fabric-api"),
        source: String::from("modrinth")
    });

    if let Ok(Some(url)) = pull_mod_file(&mods[0], "26.2").await {
        println!("download url for mod: {url}");
    }
    
    mods.push(Mod{
        id: String::from("sodium"),
        source: String::from("modrinth")
    });
    let config: Config = Config {
        mod_loader: String::from("fabric"),
        version: String::from("26.2"),
        mods: mods
    };

    let config_str = yaml_serde::to_string(&config);
    match config_str {
        Result::Ok(s) => println!("{}", s),
        Result::Err(_) => println!("failed")
    };

    let new_config: Config = match load_yaml("./src/test.yaml") {
        Ok(c) => c,
        Err(_) => Config {..config}
    };

    let config_str = yaml_serde::to_string(&new_config);
    match config_str {
        Result::Ok(s) => println!("{}", s),
        Result::Err(_) => println!("failed")
    };

    let _ = future::try_join_all(new_config.mods.iter().map(|mod_| pull_and_save_mod(&mod_, &new_config.version, &new_config.mod_loader, "./output_dir"))).await.unwrap();

}
