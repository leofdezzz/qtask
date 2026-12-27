//! Finds out the project from the git repository of the current folder.

use std::path::{Path, PathBuf};
use std::{env, fs};

use crate::text;

/// The name of the current repository, if there is one.
pub fn current_project() -> Option<String> {
    project_of(&env::current_dir().ok()?, dirs::home_dir().as_deref())
}

fn project_of(dir: &Path, home: Option<&Path>) -> Option<String> {
    let root = dir.ancestors().find(|dir| dir.join(".git").exists())?;
    // A dotfiles repository in the home folder would claim everything below it.
    if Some(root) == home {
        return None;
    }
    let repo = main_repo(root).unwrap_or_else(|| root.to_owned());
    text::one_line(&repo.file_name()?.to_string_lossy())
}

/// In a linked worktree, `.git` is a file that points to `<repo>/.git/worktrees/<name>`.
/// All the worktrees of a repository belong to the same project.
fn main_repo(root: &Path) -> Option<PathBuf> {
    let pointer = fs::read_to_string(root.join(".git")).ok()?;
    let git_dir = root.join(pointer.strip_prefix("gitdir:")?.trim());
    let git_dir = git_dir.canonicalize().ok()?;

    let worktrees = git_dir.parent()?;
    if worktrees.file_name()? != "worktrees" {
        return None; // A submodule, which is a project of its own.
    }
    let common_dir = worktrees.parent()?;
    if common_dir.file_name()?.to_string_lossy().starts_with('.') {
        common_dir.parent().map(Path::to_owned)
    } else {
        Some(common_dir.with_extension("")) // A bare repository: `<repo>.git`.
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn temp_dir_with(folders: &[&str]) -> TempDir {
        let temp = tempfile::tempdir().unwrap();
        for folder in folders {
            fs::create_dir_all(temp.path().join(folder)).unwrap();
        }
        temp
    }

    #[test]
    fn uses_the_repository_folder_from_any_subfolder() {
        let temp = temp_dir_with(&["api/.git", "api/src/deep", "loose"]);
        let project = |dir: &str| project_of(&temp.path().join(dir), None);
        assert_eq!(project("api").as_deref(), Some("api"));
        assert_eq!(project("api/src/deep").as_deref(), Some("api"));
        assert_eq!(project("loose"), None);
    }

    #[test]
    fn ignores_a_repository_in_the_home_folder() {
        let temp = temp_dir_with(&["home/.git", "home/notes"]);
        let home = temp.path().join("home");
        assert_eq!(project_of(&home.join("notes"), Some(&home)), None);
    }

    #[test]
    fn worktrees_belong_to_their_main_repository() {
        let temp = temp_dir_with(&[
            "api/.git/worktrees/fix",
            "web.git/worktrees/fix",
            "api-fix",
            "web-fix",
        ]);
        let link = |worktree: &str, git_dir: &str| {
            let pointer = format!("gitdir: ../{git_dir}\n");
            fs::write(temp.path().join(worktree).join(".git"), pointer).unwrap();
            project_of(&temp.path().join(worktree), None)
        };
        assert_eq!(
            link("api-fix", "api/.git/worktrees/fix").as_deref(),
            Some("api")
        );
        assert_eq!(
            link("web-fix", "web.git/worktrees/fix").as_deref(),
            Some("web")
        );
    }

    #[test]
    fn submodules_are_their_own_project() {
        let temp = temp_dir_with(&["api/.git/modules/lib", "api/lib"]);
        let submodule = temp.path().join("api/lib");
        fs::write(submodule.join(".git"), "gitdir: ../.git/modules/lib").unwrap();
        assert_eq!(project_of(&submodule, None).as_deref(), Some("lib"));
    }
}
