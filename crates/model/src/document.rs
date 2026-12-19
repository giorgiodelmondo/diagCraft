use crate::PassThrough;
use crate::page::{Page, PageId};
use kurbo::Rect;

/// A diagram document: pages in order and document-level pass-through data.
///
/// Pure data: undo, recalculation and change notification belong to the engine.
#[derive(Clone, Debug, PartialEq)]
pub struct Document {
    /// The pages; a document holds at least one.
    pub pages: Vec<Page>,
    /// Opaque data kept from imported files (VSDX package parts such as the theme).
    pub pass_through: PassThrough,
}

impl Default for Document {
    /// One empty page named `Page-1`.
    fn default() -> Self {
        Document { pages: vec![Page::new("Page-1")], pass_through: PassThrough::new() }
    }
}

impl Document {
    /// A document with no pages (for readers that add them).
    pub fn empty() -> Self {
        Document { pages: Vec::new(), pass_through: PassThrough::new() }
    }

    /// The name a new page gets: `Page-N` with N one past the page count.
    pub fn next_page_name(&self) -> String {
        format!("Page-{}", self.pages.len() + 1)
    }

    /// Appends a new empty page with the next default name and returns its index.
    pub fn add_page(&mut self) -> usize {
        let page = Page::new(self.next_page_name());
        self.pages.push(page);
        self.pages.len() - 1
    }

    pub fn page_index(&self, id: PageId) -> Option<usize> {
        self.pages.iter().position(|p| p.id == id)
    }

    /// The background pages drawn behind page `index`, the farthest first: its background, that
    /// page's background and so on (a loop or a missing page ends the chain).
    pub fn background_chain(&self, index: usize) -> Vec<usize> {
        let mut chain: Vec<usize> = Vec::new();
        let mut at = self.pages.get(index).and_then(|p| p.back_page);
        while let Some(i) = at.and_then(|id| self.page_index(id)) {
            if i == index || chain.contains(&i) {
                break;
            }
            chain.push(i);
            at = self.pages[i].back_page;
        }
        chain.reverse();
        chain
    }

    /// The pages printed or exported as "all pages": every page but the backgrounds, which show
    /// behind the pages that use them (all pages when every page is a background).
    pub fn foreground_pages(&self) -> Vec<usize> {
        let pages: Vec<usize> = (0..self.pages.len()).filter(|&i| !self.pages[i].background).collect();
        if pages.is_empty() { (0..self.pages.len()).collect() } else { pages }
    }

    /// The background pages, by index.
    pub fn background_pages(&self) -> Vec<usize> {
        (0..self.pages.len()).filter(|&i| self.pages[i].background).collect()
    }

    /// Inserts `page` at `index` (appends when out of range) and returns where it went.
    pub fn insert_page(&mut self, page: Page, index: Option<usize>) -> usize {
        match index {
            Some(i) if i <= self.pages.len() => {
                self.pages.insert(i, page);
                i
            }
            _ => {
                self.pages.push(page);
                self.pages.len() - 1
            }
        }
    }

    /// Removes page `index`.
    pub fn take_page(&mut self, index: usize) -> Option<Page> {
        (index < self.pages.len()).then(|| self.pages.remove(index))
    }

    /// Moves page `from` to `to`; false when either is out of range.
    pub fn move_page(&mut self, from: usize, to: usize) -> bool {
        if from >= self.pages.len() || to >= self.pages.len() {
            return false;
        }
        let page = self.pages.remove(from);
        self.pages.insert(to, page);
        true
    }

    /// Re-applies Auto Size to every page; returns whether a page rectangle changed.
    pub fn update_auto_size(&mut self, extra: &dyn Fn(&crate::Shape) -> Option<Rect>) -> bool {
        let mut any = false;
        for page in &mut self.pages {
            any |= page.update_auto_size(extra);
        }
        any
    }
}
