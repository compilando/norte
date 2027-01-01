//! `pane.link`: which link to ask the core for. One rule for both
//! frontends, so the TUI and the window never name it differently.

use norte_proto::VPath;

/// The link `pane.link` creates for `target` (the entry under the cursor):
/// in `dest_dir` (the other pane), under the target's OWN name, byte for
/// byte — nothing typed, so nothing to decode or re-encode (rule 1).
/// Returns `(link, target)`, or `None` for a root, which has no name.
///
/// ```
/// use norte_proto::VPath;
/// let target = VPath::parse("file:///home/docs/a%FF.txt").expect("wire");
/// let dest = VPath::parse("file:///tmp").expect("wire");
/// let (link, to) = norte_frontend::link::request(&target, &dest).expect("a name");
/// assert_eq!(link.to_string(), "file:///tmp/a%FF.txt");
/// assert_eq!(to, target);
/// ```
#[must_use]
pub fn request(target: &VPath, dest_dir: &VPath) -> Option<(VPath, VPath)> {
    let name = target.file_name()?.clone();
    Some((dest_dir.join(name), target.clone()))
}
