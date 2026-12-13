//! What is captured of the serial data (MAX-152): the recordings and the session backup
//! (`recorder`), the session store (`session`), reading a session back (`restore`), the
//! terminal screenshots (`screenshot`), the session browser's tree (`tree`), the search
//! through the sessions (`search`, MAX-221), the thread writing the capture files (`writer`,
//! MAX-321)

mod recorder;
mod restore;
mod screenshot;
mod search;
mod session;
mod tree;
mod writer;

// Re-exports
pub use recorder::{CommentsSave, Recorder, RecordingWriter, Stream, WriterLag};
pub use restore::{
    RESTORE_RAW_TAIL, TimedChunk, group_separator, hit_separator, read_tail_bytes, read_tail_lines,
    read_times, restore_separator, tail_lines_len, tail_start, timed_chunks, timed_ranges,
};
pub use screenshot::{Screenshot, ScreenshotFormat};
pub use search::{Direction, SearchReport, SessionFilter, line_end, spawn_search};
pub use session::{
    CaptureDevice, CaptureFormat, CaptureLine, CaptureSource, DeleteReport, PruneReport,
    RecordingMeta, Session, SessionLimits, TerminalSize, clean_session_name, delete_sessions,
    find_last_session, hostname, list_sessions, name_finished_session, prune_sessions,
    read_one_session, recording_raw, session_name_notice,
};
pub use tree::{DEFAULT_GROUP_BY, GroupLevel, NodeKind, SessionNode, session_list, session_tree};
pub use writer::MAX_QUEUED;

#[cfg(test)]
#[path = "tests/capture.rs"]
pub mod tests;
