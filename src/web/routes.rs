//! Written by `sdo` from the files in `routes/`. What is changed here is lost.

use ::askamastar::RouterExt as _;

#[path = "routes"]
pub mod __root {
    #[path = "__root.rs"]
    mod __file;
    pub use __file::*;
}

#[path = "routes"]
pub mod index {
    #[path = "index.rs"]
    mod __file;
    pub use __file::*;

    #[path = "index/-actions.rs"]
    pub mod _actions;

    #[path = "index/-add.rs"]
    pub mod _add;

    #[path = "index/-destination.rs"]
    pub mod _destination;

    #[path = "index/-download.rs"]
    pub mod _download;
}

#[rustfmt::skip]
pub fn router() -> ::axum::Router<__root::Context> {
    ::axum::Router::new()
        .page::<index::Downloads>()           // GET  /
        .handle(index::_add::fresh)           // GET  /add
        .handle(index::_add::add)             // POST /add
        .handle(index::_destination::browse)  // GET  /browse
        .handle(index::_actions::pause)       // POST /downloads/{gid}/pause
        .handle(index::_actions::remove)      // POST /downloads/{gid}/remove
        .handle(index::_actions::resume)      // POST /downloads/{gid}/resume
        .handle(index::_destination::mkdir)   // POST /mkdir
}
