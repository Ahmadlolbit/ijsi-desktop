//! `intellij.yaml` extraction and merge (PARITY 7, 8).
//!
//! `intellij.yaml` is a general IntelliJ project-settings file; `sharedIndex` is only one of
//! several sections a team may commit. So we MERGE rather than overwrite, and the merge must be a
//! **fixed point** (`merge(merge(x)) == merge(x)`) so re-running never pushes a needless PR.

use std::path::Path;

use crate::error::{CoreError, Result};

/// The four top-level keys this tool manages (extracted from the indexer, dropped on merge).
const MANAGED: &[&str] = &["sharedIndex", "sharedIndexes", "consents", "indexLookup"];

/// The top-level key of a line (text before the first `:`), if the line begins at column 0 with an
/// identifier `[A-Za-z_][A-Za-z0-9_.-]*` immediately followed by `:`. Mirrors the awk `topkey`.
fn topkey(line: &str) -> Option<&str> {
    let bytes = line.as_bytes();
    let first = *bytes.first()?;
    if !(first.is_ascii_alphabetic() || first == b'_') {
        return None;
    }
    let mut i = 1;
    while i < bytes.len() {
        let c = bytes[i];
        if c == b':' {
            return Some(&line[..i]);
        }
        if !(c.is_ascii_alphanumeric() || c == b'_' || c == b'.' || c == b'-') {
            return None;
        }
        i += 1;
    }
    None
}

/// Whether a line looks like YAML content (mirrors the awk `yamlish`): indented non-space, a
/// `- ` list item, or a top-level `key:`.
fn yamlish(line: &str) -> bool {
    let trimmed = line.trim_start();
    if trimmed.len() < line.len() && !trimmed.is_empty() {
        return true; // leading whitespace then a non-space char
    }
    let bytes = line.as_bytes();
    if bytes.len() >= 2 && bytes[0] == b'-' && bytes[1].is_ascii_whitespace() {
        return true; // "- " list item
    }
    topkey(line).is_some()
}

/// Pull the shared-index YAML block out of the indexer's stdout log (PARITY 7). Returns the block
/// (no trailing newline) iff it is non-empty and contains a managed top-level key.
pub fn extract(log: &str) -> Option<String> {
    let mut started = false;
    let mut blank = 0;
    let mut out: Vec<&str> = Vec::new();

    for line in log.lines() {
        if !started {
            match topkey(line) {
                Some(k) if MANAGED.contains(&k) => started = true,
                _ => continue,
            }
        }
        // started block (also runs for the trigger line)
        if line.trim().is_empty() {
            blank += 1;
            if blank > 1 {
                break;
            }
            continue;
        }
        if let Some(k) = topkey(line) {
            if !MANAGED.contains(&k) {
                break; // an unmanaged column-0 key ends the block
            }
        }
        if !yamlish(line) {
            break;
        }
        blank = 0;
        out.push(line);
    }

    if out.is_empty() {
        return None;
    }
    let has_managed = out
        .iter()
        .any(|l| topkey(l).map(|k| MANAGED.contains(&k)).unwrap_or(false));
    if !has_managed {
        return None;
    }
    Some(out.join("\n"))
}

/// Merge `block` into the existing `intellij.yaml` content (PARITY 8). Keeps every top-level
/// section except the managed ones, drops trailing blank lines (so the merge is a fixed point),
/// then appends exactly one blank line and the block. Always ends with a single newline.
pub fn merge(existing: Option<&str>, block: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut dropping = false;
    let mut pending = 0;

    if let Some(existing) = existing {
        for line in existing.lines() {
            if let Some(k) = topkey(line) {
                dropping = MANAGED.contains(&k);
            } else if line.starts_with('#') {
                // a column-0 comment starts a fresh section
                dropping = false;
            }
            if dropping {
                continue;
            }
            if line.trim().is_empty() {
                pending += 1;
                continue;
            }
            for _ in 0..pending {
                out.push(String::new());
            }
            pending = 0;
            out.push(line.to_string());
        }
    }

    let mut result = out.join("\n");
    if !result.is_empty() {
        // end the last preserved line, then one separating blank line
        result.push('\n');
        result.push('\n');
    }
    result.push_str(block);
    if !result.ends_with('\n') {
        result.push('\n');
    }
    result
}

/// Undo a previous git-exclude of `intellij.yaml` so the file is committable again (PARITY 8).
/// Only ever touches the local `.git/info/exclude`.
pub fn unignore(repo: &Path) -> Result<()> {
    let exclude = repo.join(".git/info/exclude");
    if !exclude.is_file() {
        return Ok(());
    }
    let content = std::fs::read_to_string(&exclude).map_err(|e| CoreError::io(&exclude, e))?;
    if !content.lines().any(|l| l == "/intellij.yaml") {
        return Ok(());
    }
    let kept: Vec<&str> = content.lines().filter(|l| *l != "/intellij.yaml").collect();
    let mut new = kept.join("\n");
    if !new.is_empty() {
        new.push('\n');
    }
    std::fs::write(&exclude, new).map_err(|e| CoreError::io(&exclude, e))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = "\
Indexing project...
some progress line
sharedIndex:
  url: https://minio.example.com/indexes
  sources:
    - kind: shared
consents:
  - kind: shared-indexes
    decision: yes
Done. Wrote index.
";

    #[test]
    fn extract_pulls_managed_block_only() {
        let block = extract(LOG).unwrap();
        assert!(block.starts_with("sharedIndex:"));
        assert!(block.contains("consents:"));
        assert!(block.contains("    - kind: shared"));
        assert!(!block.contains("Indexing project"));
        assert!(!block.contains("Done."));
    }

    #[test]
    fn extract_none_without_block() {
        assert!(extract("just\nlog\nlines\n").is_none());
    }

    #[test]
    fn merge_preserves_other_sections_and_replaces_managed() {
        let existing = "\
team:
  owner: platform

sharedIndex:
  url: OLD
";
        let block = "sharedIndex:\n  url: NEW";
        let merged = merge(Some(existing), block);
        assert!(merged.contains("team:"));
        assert!(merged.contains("owner: platform"));
        assert!(merged.contains("url: NEW"));
        assert!(!merged.contains("url: OLD"));
        // exactly one blank line between preserved content and the block
        assert!(merged.contains("owner: platform\n\nsharedIndex:"));
        assert!(merged.ends_with('\n'));
    }

    #[test]
    fn merge_is_a_fixed_point() {
        let existing = "\
team:
  owner: platform
sharedIndex:
  url: OLD
";
        let block = "sharedIndex:\n  url: NEW\nconsents:\n  - kind: x";
        let once = merge(Some(existing), block);
        let twice = merge(Some(&once), block);
        assert_eq!(once, twice, "merge(merge(x)) must equal merge(x)");
    }

    #[test]
    fn merge_without_existing_is_just_the_block() {
        assert_eq!(
            merge(None, "sharedIndex:\n  url: x"),
            "sharedIndex:\n  url: x\n"
        );
        assert_eq!(
            merge(Some(""), "sharedIndex:\n  url: x"),
            "sharedIndex:\n  url: x\n"
        );
    }

    #[test]
    fn comment_resets_dropping() {
        // A column-0 comment after a managed section starts a fresh (kept) section.
        let existing = "\
sharedIndex:
  url: OLD
# team settings
team:
  owner: platform
";
        let merged = merge(Some(existing), "sharedIndex:\n  url: NEW");
        assert!(merged.contains("# team settings"));
        assert!(merged.contains("team:"));
        assert!(merged.contains("owner: platform"));
        assert!(!merged.contains("url: OLD"));
    }
}
