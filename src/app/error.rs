/// Failures that stop a run before anything is deleted.
///
/// Example: a folder under the start path that cannot be read becomes
/// [`Error::Walk`]. Failed deletes are reported per path instead.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("failed to walk directory, nothing was deleted: {0}")]
    Walk(String),
}
