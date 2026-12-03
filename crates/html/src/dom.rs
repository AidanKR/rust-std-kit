//! A small arena DOM.

use std::cell::Cell;

/// Index of a node in a [`Document`].
///
/// ```
/// let doc = stdkit_html::parse("<p>x</p>");
/// let p = doc.children(doc.root())[0];
/// assert_eq!(doc.tag(p), Some("p"));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeId(pub(crate) usize);

/// What a node is.
///
/// ```
/// use stdkit_html::{parse, NodeKind};
/// let doc = parse("<!-- c -->t");
/// let kids = doc.children(doc.root());
/// assert!(matches!(doc.kind(kids[0]), NodeKind::Comment(c) if c == " c "));
/// assert!(matches!(doc.kind(kids[1]), NodeKind::Text(t) if t == "t"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NodeKind {
    /// The document root.
    Root,
    /// An element with a lower-case tag name and attributes in source order.
    Element {
        /// Tag name, lower case.
        name: String,
        /// `(name, value)` pairs; names lower case, values with character references decoded.
        attrs: Vec<(String, String)>,
    },
    /// Text with character references decoded.
    Text(String),
    /// A comment.
    Comment(String),
}

#[derive(Debug, Clone)]
pub(crate) struct Node {
    pub(crate) kind: NodeKind,
    pub(crate) parent: Option<NodeId>,
    pub(crate) children: Vec<NodeId>,
    /// Last known position in the parent's `children`; a hint, checked before use.
    pub(crate) index: Cell<usize>,
}

/// A parsed HTML document.
///
/// ```
/// let doc = stdkit_html::parse("<div id=a><p>Hi <b>there</b></p></div>");
/// let div = doc.find_all(doc.root(), "div")[0];
/// assert_eq!(doc.attr(div, "id"), Some("a"));
/// assert_eq!(doc.text_content(div), "Hi there");
/// ```
#[derive(Debug, Clone)]
pub struct Document {
    pub(crate) nodes: Vec<Node>,
}

impl Document {
    pub(crate) fn new() -> Document {
        Document { nodes: vec![Node { kind: NodeKind::Root, parent: None, children: Vec::new(), index: Cell::new(0) }] }
    }

    pub(crate) fn add(&mut self, parent: NodeId, kind: NodeKind) -> NodeId {
        let id = NodeId(self.nodes.len());
        let index = Cell::new(self.nodes[parent.0].children.len());
        self.nodes.push(Node { kind, parent: Some(parent), children: Vec::new(), index });
        self.nodes[parent.0].children.push(id);
        id
    }

    /// The root node.
    ///
    /// ```
    /// let doc = stdkit_html::parse("");
    /// assert!(doc.children(doc.root()).is_empty());
    /// ```
    pub fn root(&self) -> NodeId {
        NodeId(0)
    }

    /// The node's kind.
    ///
    /// ```
    /// let doc = stdkit_html::parse("x");
    /// assert_eq!(doc.kind(doc.root()), &stdkit_html::NodeKind::Root);
    /// ```
    pub fn kind(&self, id: NodeId) -> &NodeKind {
        &self.nodes[id.0].kind
    }

    /// Child nodes in order.
    ///
    /// ```
    /// let doc = stdkit_html::parse("<p>a</p><p>b</p>");
    /// assert_eq!(doc.children(doc.root()).len(), 2);
    /// ```
    pub fn children(&self, id: NodeId) -> &[NodeId] {
        &self.nodes[id.0].children
    }

    /// Parent node (`None` for the root).
    ///
    /// ```
    /// let doc = stdkit_html::parse("<p>a</p>");
    /// let p = doc.children(doc.root())[0];
    /// assert_eq!(doc.parent(p), Some(doc.root()));
    /// ```
    pub fn parent(&self, id: NodeId) -> Option<NodeId> {
        self.nodes[id.0].parent
    }

    /// Tag name of an element.
    ///
    /// ```
    /// let doc = stdkit_html::parse("<SPAN>x</SPAN>");
    /// assert_eq!(doc.tag(doc.children(doc.root())[0]), Some("span"));
    /// ```
    pub fn tag(&self, id: NodeId) -> Option<&str> {
        match &self.nodes[id.0].kind {
            NodeKind::Element { name, .. } => Some(name),
            _ => None,
        }
    }

    /// Attribute value of an element.
    ///
    /// ```
    /// let doc = stdkit_html::parse("<a href='/x?a=1&amp;b=2'>l</a>");
    /// assert_eq!(doc.attr(doc.children(doc.root())[0], "href"), Some("/x?a=1&b=2"));
    /// ```
    pub fn attr(&self, id: NodeId, name: &str) -> Option<&str> {
        match &self.nodes[id.0].kind {
            NodeKind::Element { attrs, .. } => attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str()),
            _ => None,
        }
    }

    /// Concatenated text of all descendant text nodes.
    ///
    /// ```
    /// let doc = stdkit_html::parse("<p>a<i>b</i>c</p>");
    /// assert_eq!(doc.text_content(doc.root()), "abc");
    /// ```
    pub fn text_content(&self, id: NodeId) -> String {
        let mut out = String::new();
        self.walk(id, &mut |d, n| {
            if let NodeKind::Text(t) = d.kind(n) {
                out.push_str(t);
            }
        });
        out
    }

    /// All descendant elements with tag `name`, in document order.
    ///
    /// ```
    /// let doc = stdkit_html::parse("<ul><li>a<li>b</ul>");
    /// assert_eq!(doc.find_all(doc.root(), "li").len(), 2);
    /// ```
    pub fn find_all(&self, id: NodeId, name: &str) -> Vec<NodeId> {
        let mut out = Vec::new();
        self.walk(id, &mut |d, n| {
            if n != id && d.tag(n) == Some(name) {
                out.push(n);
            }
        });
        out
    }

    /// Visits `id` and its descendants in document order.
    pub(crate) fn walk(&self, id: NodeId, f: &mut impl FnMut(&Document, NodeId)) {
        let mut stack = vec![id];
        while let Some(n) = stack.pop() {
            f(self, n);
            stack.extend(self.nodes[n.0].children.iter().rev());
        }
    }

    /// Element children (no text or comments).
    pub(crate) fn elements(&self, id: NodeId) -> Vec<NodeId> {
        self.nodes[id.0].children.iter().copied().filter(|&c| self.tag(c).is_some()).collect()
    }

    /// Creates a detached element.
    pub(crate) fn create(&mut self, name: &str) -> NodeId {
        let id = NodeId(self.nodes.len());
        let kind = NodeKind::Element { name: name.to_string(), attrs: Vec::new() };
        self.nodes.push(Node { kind, parent: None, children: Vec::new(), index: Cell::new(0) });
        id
    }

    /// Parent of `id` and its position among the parent's children. Searches outward from the
    /// cached position, so walking siblings while earlier ones are removed stays cheap.
    pub(crate) fn position(&self, id: NodeId) -> Option<(NodeId, usize)> {
        let p = self.nodes[id.0].parent?;
        let kids = &self.nodes[p.0].children;
        let hint = self.nodes[id.0].index.get().min(kids.len().checked_sub(1)?);
        let i = match kids[..=hint].iter().rposition(|&k| k == id) {
            Some(i) => i,
            None => hint + kids[hint..].iter().position(|&k| k == id)?,
        };
        self.nodes[id.0].index.set(i);
        Some((p, i))
    }

    /// The next node with the same parent.
    pub(crate) fn next_sibling(&self, id: NodeId) -> Option<NodeId> {
        let (p, i) = self.position(id)?;
        let next = *self.nodes[p.0].children.get(i + 1)?;
        self.nodes[next.0].index.set(i + 1);
        Some(next)
    }

    /// Removes `id` from its parent (the subtree stays in the arena, unreachable).
    pub(crate) fn detach(&mut self, id: NodeId) {
        if let Some((p, i)) = self.position(id) {
            let kids = &mut self.nodes[p.0].children;
            kids.remove(i);
            if let Some(&k) = kids.get(i) {
                self.nodes[k.0].index.set(i);
            }
        }
        self.nodes[id.0].parent = None;
    }

    /// [`Document::detach`] for many nodes at once, one pass over each affected parent.
    pub(crate) fn detach_all(&mut self, ids: &[NodeId]) {
        let mut gone = vec![false; self.nodes.len()];
        let mut parents = Vec::new();
        for &id in ids {
            if let Some(p) = self.nodes[id.0].parent.take() {
                gone[id.0] = true;
                parents.push(p);
            }
        }
        parents.sort_unstable();
        parents.dedup();
        for p in parents {
            let mut kids = std::mem::take(&mut self.nodes[p.0].children);
            kids.retain(|c| !gone[c.0]);
            for (i, &k) in kids.iter().enumerate() {
                self.nodes[k.0].index.set(i);
            }
            self.nodes[p.0].children = kids;
        }
    }

    /// Moves `child` to the end of `parent`'s children.
    pub(crate) fn append(&mut self, parent: NodeId, child: NodeId) {
        self.detach(child);
        self.nodes[child.0].parent = Some(parent);
        self.nodes[child.0].index.set(self.nodes[parent.0].children.len());
        self.nodes[parent.0].children.push(child);
    }

    /// Moves all children of `from` to the end of `to`'s children, in order.
    pub(crate) fn move_children(&mut self, from: NodeId, to: NodeId) {
        let kids = std::mem::take(&mut self.nodes[from.0].children);
        let base = self.nodes[to.0].children.len();
        for (i, &k) in kids.iter().enumerate() {
            self.nodes[k.0].parent = Some(to);
            self.nodes[k.0].index.set(base + i);
        }
        self.nodes[to.0].children.extend(kids);
    }

    /// Puts `new` where `old` is; `old` becomes detached.
    pub(crate) fn replace(&mut self, old: NodeId, new: NodeId) {
        self.detach(new);
        let found = self.position(old);
        let Some(p) = self.nodes[old.0].parent.take() else { return };
        if let Some((_, i)) = found {
            self.nodes[p.0].children[i] = new;
            self.nodes[new.0].index.set(i);
        }
        self.nodes[new.0].parent = Some(p);
    }

    /// Renames an element in place.
    pub(crate) fn set_tag(&mut self, id: NodeId, tag: &str) {
        if let NodeKind::Element { name, .. } = &mut self.nodes[id.0].kind {
            *name = tag.to_string();
        }
    }
}
