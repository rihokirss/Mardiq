//! Named images stored in this user's Mardiq profile. Only header-logo
//! may reference these files, never a document's ordinary image links.
use anyhow::{Context, Result, ensure};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

pub const PREFIX: &str = "mardiq-logo:";
pub const EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "svg", "webp"];

pub struct Library(PathBuf);

impl Default for Library {
    fn default() -> Self {
        Self(crate::document::data_dir().join("logos"))
    }
}

fn valid(name: &str) -> bool {
    !name.starts_with('.')
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || " ._-()".contains(c))
        && name
            .rsplit_once('.')
            .is_some_and(|(_, ext)| EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()))
}

impl Library {
    pub fn path(&self, name: &str) -> Result<PathBuf> {
        ensure!(valid(name), "Invalid saved logo name");
        let path = self.0.join(name);
        ensure!(
            path.symlink_metadata().is_ok_and(|m| m.is_file()),
            "Saved logo not found: {name}"
        );
        Ok(path)
    }

    pub fn names(&self) -> Result<Vec<String>> {
        if !self.0.exists() {
            return Ok(Vec::new());
        }
        let mut names = vec![];
        for entry in fs::read_dir(&self.0)? {
            let entry = entry?;
            if entry.file_type()?.is_file()
                && let Ok(name) = entry.file_name().into_string()
                && valid(&name)
            {
                names.push(name);
            }
        }
        names.sort_by_key(|s| s.to_lowercase());
        Ok(names)
    }

    pub fn import(&self, path: &Path) -> Result<String> {
        let meta = path.metadata()?;
        ensure!(
            meta.is_file() && meta.len() <= 32 << 20,
            "Expected a logo file up to 32 MiB"
        );
        let bytes = fs::read(path)?;
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        ensure!(
            EXTENSIONS.contains(&ext.as_str()),
            "Unsupported logo extension"
        );
        if ext == "svg" {
            resvg::usvg::Tree::from_data(&bytes, &Default::default())
                .context("Invalid SVG logo")?;
        } else {
            image::load_from_memory_with_format(
                &bytes,
                image::ImageFormat::from_extension(&ext).context("Unsupported logo")?,
            )
            .context("Invalid logo image")?;
        }
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Logo")
            .replace(|c: char| !c.is_alphanumeric() && !" ._-()".contains(c), "_");
        let stem = stem.trim_matches([' ', '.']);
        let stem = if stem.is_empty() { "Logo" } else { stem };
        fs::create_dir_all(&self.0)?;
        let mut temp = tempfile::NamedTempFile::new_in(&self.0)?;
        temp.write_all(&bytes)?;
        // Keep duplicate imports idempotent and existing document references stable.
        for n in 1.. {
            let name = if n == 1 {
                format!("{stem}.{ext}")
            } else {
                format!("{stem} ({n}).{ext}")
            };
            let dest = self.0.join(&name);
            if let Ok(existing) = self.path(&name) {
                if fs::read(existing)? == bytes {
                    return Ok(name);
                }
                continue;
            }
            temp.persist_noclobber(dest)?;
            return Ok(name);
        }
        unreachable!()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn imports_are_persistent_and_do_not_replace_existing_logos() -> Result<()> {
        let root = tempfile::tempdir()?;
        let library = Library(root.path().join("logos"));
        let path = root.path().join("Töö logo.svg");
        let first = include_bytes!("../assets/lucide/Type.svg");
        fs::write(&path, first)?;
        let name = library.import(&path)?;
        assert_eq!(library.import(&path)?, name);
        fs::write(&path, include_bytes!("../assets/lucide/List.svg"))?;
        let other = library.import(&path)?;
        assert_ne!(other, name);
        fs::remove_file(&path)?;
        assert_eq!(fs::read(library.path(&name)?)?, first);
        assert_eq!(library.names()?.len(), 2);
        fs::write(&path, "not an image")?;
        assert!(library.import(&path).is_err());
        for bad in [
            "../Töö logo.svg",
            "..\\Töö logo.svg",
            "C:\\logo.svg",
            "settings.json",
            "/file.png",
        ] {
            assert!(library.path(bad).is_err());
        }
        Ok(())
    }
}
