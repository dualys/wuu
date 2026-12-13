use core::fmt::{self, Write};

use crate::style::Theme;

/// A borrowed tree node.
#[derive(Copy, Clone)]
pub struct TreeNode<'a> {
    /// Text displayed for this node.
    pub label: &'a str,
    /// Child nodes in display order.
    pub children: &'a [Self],
}

impl<'a> TreeNode<'a> {
    /// Creates a leaf node.
    #[must_use]
    pub const fn new(label: &'a str) -> Self {
        Self {
            label,
            children: &[],
        }
    }

    /// Creates a node with borrowed children.
    #[must_use]
    pub const fn with_children(label: &'a str, children: &'a [Self]) -> Self {
        Self { label, children }
    }
}

/// Connector characters used by a tree.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum TreeStyle {
    /// Portable ASCII connectors.
    #[default]
    Ascii,
    /// Unicode box-drawing connectors.
    Unicode,
}

/// An allocation-free view over one or more root nodes.
///
/// Nodes and their children are borrowed; the tree renders each root in
/// order. Traversal is recursive and uses stack space proportional to depth.
///
/// ```
/// use wuu::{Tree, TreeNode, TreeStyle};
///
/// let files = [TreeNode::new("lib.rs"), TreeNode::new("main.rs")];
/// let roots = [TreeNode::with_children("src", &files)];
/// let mut output = String::new();
/// Tree::new(&roots).with_style(TreeStyle::Unicode).write_to(&mut output).unwrap();
/// assert_eq!(output, "src\n├── lib.rs\n└── main.rs\n");
/// ```
pub struct Tree<'a> {
    roots: &'a [TreeNode<'a>],
    style: TreeStyle,
}

struct Ancestor<'a> {
    parent: Option<&'a Self>,
    has_next: bool,
}

impl<'a> Tree<'a> {
    /// Creates a tree from borrowed root nodes.
    #[must_use]
    pub const fn new(roots: &'a [TreeNode<'a>]) -> Self {
        Self {
            roots,
            style: TreeStyle::Ascii,
        }
    }

    /// Chooses the connector style.
    #[must_use]
    pub const fn with_style(mut self, style: TreeStyle) -> Self {
        self.style = style;
        self
    }

    /// Applies the tree connector style from a theme.
    #[must_use]
    pub const fn with_theme(self, theme: &Theme) -> Self {
        self.with_style(theme.tree)
    }

    /// Writes each root and its descendants to the destination.
    ///
    /// Control characters in labels are displayed as spaces.
    pub fn write_to<W: Write>(&self, output: &mut W) -> fmt::Result {
        for root in self.roots {
            crate::text::write_text(output, root.label)?;
            output.write_char('\n')?;
            self.write_children(output, root.children, None)?;
        }
        Ok(())
    }

    fn write_children<W: Write>(
        &self,
        output: &mut W,
        children: &[TreeNode<'_>],
        ancestors: Option<&Ancestor<'_>>,
    ) -> fmt::Result {
        for (index, node) in children.iter().enumerate() {
            let has_next = index + 1 < children.len();
            self.write_ancestors(output, ancestors)?;
            output.write_str(match (self.style, has_next) {
                (TreeStyle::Ascii, true) => "|-- ",
                (TreeStyle::Ascii, false) => "`-- ",
                (TreeStyle::Unicode, true) => "├── ",
                (TreeStyle::Unicode, false) => "└── ",
            })?;
            crate::text::write_text(output, node.label)?;
            output.write_char('\n')?;
            let ancestor = Ancestor {
                parent: ancestors,
                has_next,
            };
            self.write_children(output, node.children, Some(&ancestor))?;
        }
        Ok(())
    }

    fn write_ancestors<W: Write>(
        &self,
        output: &mut W,
        ancestor: Option<&Ancestor<'_>>,
    ) -> fmt::Result {
        if let Some(ancestor) = ancestor {
            self.write_ancestors(output, ancestor.parent)?;
            output.write_str(match (self.style, ancestor.has_next) {
                (TreeStyle::Ascii, true) => "|   ",
                (TreeStyle::Unicode, true) => "│   ",
                (_, false) => "    ",
            })?;
        }
        Ok(())
    }

    /// Prints the tree on the configured terminal.
    pub fn print(&self) {
        if let Some(term) = crate::TERMINAL.lock().as_mut() {
            let _ = self.write_to(&mut crate::framebuffer::TerminalWriter::new(term));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Tree, TreeNode, TreeStyle};

    #[test]
    fn renders_nested_nodes_and_multiple_roots() {
        let files = [TreeNode::new("lib.rs"), TreeNode::new("main.rs")];
        let children = [
            TreeNode::with_children("src", &files),
            TreeNode::new("Cargo.toml"),
        ];
        let roots = [
            TreeNode::with_children("project", &children),
            TreeNode::new("other"),
        ];
        let mut output = String::new();
        Tree::new(&roots).write_to(&mut output).unwrap();
        assert_eq!(
            output,
            "project\n|-- src\n|   |-- lib.rs\n|   `-- main.rs\n`-- Cargo.toml\nother\n"
        );
        output.clear();
        Tree::new(&roots)
            .with_style(TreeStyle::Unicode)
            .write_to(&mut output)
            .unwrap();
        assert_eq!(
            output,
            "project\n├── src\n│   ├── lib.rs\n│   └── main.rs\n└── Cargo.toml\nother\n"
        );
    }
}
