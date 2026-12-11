mod support;

use std::error::Error;

use gitserious_app::{DraftStore, RepositoryRoot, SavedDraft, SavedProperty};
use gitserious_fs::GitDraftStore;
use support::{git, repository};
use tempfile::TempDir;

fn draft(subject: &str) -> SavedDraft {
    SavedDraft {
        taxonomy: "conventional".into(),
        fingerprint: "sha256:00".into(),
        commit_type: "feat".into(),
        subject: subject.into(),
        properties: vec![
            SavedProperty {
                key: "intent".into(),
                text: "first line\nsecond line".into(),
            },
            SavedProperty {
                key: "constraints".into(),
                text: String::new(),
            },
        ],
        breaking_change: String::new(),
    }
}

#[test]
fn a_draft_round_trips_stays_out_of_status_and_discards() -> Result<(), Box<dyn Error>> {
    let temp = repository()?;
    let root = RepositoryRoot::new(temp.path().to_path_buf())?;
    assert_eq!(GitDraftStore.load(&root)?, None);

    GitDraftStore.save(&root, &draft("(tui): keep drafts"))?;
    GitDraftStore.save(&root, &draft(": the latest wins"))?;

    assert_eq!(GitDraftStore.load(&root)?, Some(draft(": the latest wins")));
    let status = git(temp.path(), &["status", "--porcelain", "--ignored"])?;
    assert!(status.stdout.is_empty(), "the draft lives under .git");
    GitDraftStore.discard(&root)?;
    assert_eq!(GitDraftStore.load(&root)?, None);
    GitDraftStore.discard(&root)?;
    Ok(())
}

#[test]
fn a_draft_that_says_whether_conditionals_apply_loads_without_it() -> Result<(), Box<dyn Error>> {
    let temp = repository()?;
    let root = RepositoryRoot::new(temp.path().to_path_buf())?;
    let path = git(
        temp.path(),
        &["rev-parse", "--git-path", "gitserious/draft.toml"],
    )?;
    let path = temp.path().join(String::from_utf8(path.stdout)?.trim_end());
    std::fs::create_dir_all(path.parent().ok_or("the draft path has no directory")?)?;
    std::fs::write(
        &path,
        r#"taxonomy = "conventional"
fingerprint = "sha256:00"
commit-type = "feat"
subject = ": keep old drafts"
breaking-change = ""

[[properties]]
key = "intent"
text = "first line\nsecond line"

[[properties]]
key = "constraints"
text = ""
applies = false
"#,
    )?;

    assert_eq!(GitDraftStore.load(&root)?, Some(draft(": keep old drafts")));
    GitDraftStore.save(&root, &draft(": keep old drafts"))?;
    assert!(!std::fs::read_to_string(&path)?.contains("applies"));
    Ok(())
}

#[test]
fn each_linked_worktree_keeps_its_own_draft() -> Result<(), Box<dyn Error>> {
    let temp = repository()?;
    git(
        temp.path(),
        &["commit", "-q", "--allow-empty", "-m", "base"],
    )?;
    let linked_parent = TempDir::new()?;
    let linked = linked_parent.path().join("linked");
    git(
        temp.path(),
        &["worktree", "add", "-q", &linked.to_string_lossy()],
    )?;
    let main = RepositoryRoot::new(temp.path().to_path_buf())?;
    let other = RepositoryRoot::new(linked)?;

    GitDraftStore.save(&main, &draft(": main"))?;
    GitDraftStore.save(&other, &draft(": linked"))?;

    assert_eq!(GitDraftStore.load(&main)?, Some(draft(": main")));
    assert_eq!(GitDraftStore.load(&other)?, Some(draft(": linked")));
    Ok(())
}
