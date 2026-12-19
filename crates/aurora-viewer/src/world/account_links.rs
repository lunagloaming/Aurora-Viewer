//! A readable name for each account's folder in the transcripts' default
//! folder: the folders are named by agent id (`chat_log::store::folder`), so
//! a symbolic link named after the login name (`jane.doe`,
//! `jane.resident`; `.<grid>` added off the main grid) points at each one.
//! Made, or put right, at each login; a file or folder of that name that is
//! not one of these links is left alone. Unix only.

use std::path::Path;
use uuid::Uuid;

/// The link's name: the login name in lower case, `first.last`, with the
/// grid after it off the main grid (`chat_log::grid_name`).
pub fn link_name(first: &str, last: &str, grid: &str) -> String {
    let last = if last.trim().is_empty() { "Resident" } else { last };
    let clean = |s: &str| crate::world::chat_log::names::clean_file_name(&s.trim().to_lowercase().replace(' ', "_"));
    let base = format!("{}.{}", clean(first), clean(last));
    if grid == "agni" { base } else { format!("{base}.{}", clean(grid)) }
}

/// The link of `agent` (`first last` on `grid`) in the transcripts' default
/// folder. An empty grid (no transcripts: the demo off) makes none.
pub fn update(agent: Uuid, first: &str, last: &str, grid: &str) {
    if agent.is_nil() || grid.is_empty() || first.trim().is_empty() {
        return;
    }
    let root = crate::settings::default_chat_log_dir();
    if let Err(e) = update_in(&root, agent, &link_name(first, last, grid)) {
        log::warn!("account links: not made in {} ({e})", root.display());
    }
}

#[cfg(unix)]
fn update_in(root: &Path, agent: Uuid, name: &str) -> std::io::Result<()> {
    let target = std::path::PathBuf::from(agent.to_string());
    let link = root.join(name);
    match std::fs::symlink_metadata(&link) {
        Ok(meta) if meta.file_type().is_symlink() => {
            if std::fs::read_link(&link)? == target {
                return Ok(());
            }
            std::fs::remove_file(&link)?;
        }
        // not ours: left as it is
        Ok(_) => return Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    std::fs::create_dir_all(root.join(&target))?;
    std::os::unix::fs::symlink(&target, &link)
}

#[cfg(not(unix))]
fn update_in(_root: &Path, _agent: Uuid, _name: &str) -> std::io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_like_the_login_name() {
        assert_eq!(link_name("Jane", "Doe", "agni"), "jane.doe");
        assert_eq!(link_name("jane", "Resident", "agni"), "jane.resident");
        assert_eq!(link_name("jane", "", "agni"), "jane.resident");
        assert_eq!(link_name("Jane", "Doe", "aditi"), "jane.doe.aditi");
        assert_eq!(link_name("Jane", "Doe", "custom_example_org"), "jane.doe.custom_example_org");
    }

    #[cfg(unix)]
    #[test]
    fn links_are_made_put_right_and_never_replace_a_real_folder() {
        let root = std::env::temp_dir().join(format!("aurora-account-links-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let (a, b) = (Uuid::from_u128(1), Uuid::from_u128(2));
        update_in(&root, a, "jane.doe").unwrap();
        assert_eq!(std::fs::read_link(root.join("jane.doe")).unwrap(), Path::new(&a.to_string()));
        assert!(root.join("jane.doe").is_dir());
        update_in(&root, a, "jane.doe").unwrap();
        update_in(&root, b, "jane.doe").unwrap();
        assert_eq!(std::fs::read_link(root.join("jane.doe")).unwrap(), Path::new(&b.to_string()));
        std::fs::create_dir(root.join("bob.sample")).unwrap();
        update_in(&root, a, "bob.sample").unwrap();
        assert!(!std::fs::symlink_metadata(root.join("bob.sample")).unwrap().file_type().is_symlink());
        std::fs::remove_dir_all(root).unwrap();
    }
}
