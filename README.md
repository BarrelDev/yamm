# yamm (Yet Another Mod Manager)

YAMM is a simple, YAML-based, mod-updater written in Rust.

## Why does this exist?

This project exists for the sole purpose of helping me track and update the mods I use in my `.minecraft` folder. While other projects use instancing to handle differing mod versions, I found them cumbersome when trying to manage my daily-driver mods (like performance, zoom, etc.) that I keep in my `.minecraft` folder. Thus YAMM was born.

For now this tool only supports downloading from Modrinth.

## YAML Format

This project uses the YAML file format to specify what mods to install/update. The format is as follows:
```
mod_loader: "<insert mod loader here (fabric, neoforge, quilt, etc.)>"
version: "<insert minecraft version here>"
mods:
  - id: <insert mod id> 
    source: <insert mod source> 
  ...<insert other entries here>
```