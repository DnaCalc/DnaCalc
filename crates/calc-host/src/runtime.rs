//! The runtime's own state and commands (HOST_LAYERS 5, dc-hsr68): application state, the window table, the
//! change feed and the command entry. They belong to [`HostRuntime`](crate::automation::HostRuntime), which
//! sits below the object model that `automation` projects; the object model reaches them, never the reverse.
pub(crate) mod app_state;
pub(crate) mod separators;
pub(crate) mod book_handle;
pub(crate) mod call_stack;
pub(crate) mod caller;
pub(crate) mod exec;
pub(crate) mod feed;
pub(crate) mod window_table;

pub use exec::{Actor, ViewCommand};
pub use feed::{AppCommand, FeedEvent, MarkedArea, MarkedCopy, MousePointer, RuntimeEvent, Subscription, WrittenCopy};

pub use book_handle::BookHandle;
pub use caller::{CallerContext, FileOrigin, Grant};
