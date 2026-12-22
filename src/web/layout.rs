//! The document every page is drawn in: the kit's head, the page's own region,
//! and what belongs to the browser once the page is open (`askamastar::keep`):
//! the sheets, the question, the flash and the server's clock.

/// What `templates/layout.html` needs of a view that extends it.
pub(super) struct Layout;

impl Layout {
    pub(super) fn asset(&self, path: &str) -> String {
        super::assets::url(path)
    }
}
