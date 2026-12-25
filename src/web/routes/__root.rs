//! What is around every route: the state that they read, and the document every page is drawn in: the kit's head, the page's own region,
//! and what belongs to the browser once the page is open (`askamastar::keep`):
//! the sheets, the question, the flash and the server's clock.

/// What a page is loaded from.
pub type Context = crate::state::AppState;

/// What `templates/__root/layout.html` needs of a view that extends it.
pub struct Layout;

impl Layout {
    pub fn asset(&self, path: &str) -> String {
        crate::web::assets::url(path)
    }
}
