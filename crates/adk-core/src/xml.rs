//! A small XML tree that writes back what it read.
//!
//! Every part of a deck this crate does not model is kept as bytes, and every
//! element inside a modelled part that it does not understand is kept as one
//! of these trees. A shape that changed is written by patching the tree it was
//! read from, so the children nobody looked at come out where they went in.
//!
//! Names are kept as written, prefix and all (`a:solidFill`). PresentationML
//! files use the same prefixes everywhere in practice, and the lookups here
//! compare the local name as well, so a file with other prefixes still reads.

use std::fmt::Write as _;

use quick_xml::Reader;
use quick_xml::events::Event;

/// A node in an element's content.
#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Element(Element),
    /// Character data, unescaped.
    Text(String),
    /// A comment, CDATA section or processing instruction, written back as
    /// it was read, markup included.
    Raw(String),
}

/// One element: its name as written, its attributes (values unescaped) and
/// its content.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Element {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Node>,
}

/// A whole part: the declaration it started with and its root.
#[derive(Debug, Clone, PartialEq)]
pub struct Document {
    pub declaration: Option<String>,
    pub root: Element,
}

/// The part of a qualified name after its prefix.
pub fn local(name: &str) -> &str {
    name.rsplit_once(':').map_or(name, |(_, local)| local)
}

impl Element {
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into(), attrs: Vec::new(), children: Vec::new() }
    }

    /// Builder: add an attribute.
    pub fn with_attr(mut self, key: &str, value: impl Into<String>) -> Self {
        self.set_attr(key, value);
        self
    }

    /// Builder: add a child element.
    pub fn with_child(mut self, child: Element) -> Self {
        self.children.push(Node::Element(child));
        self
    }

    /// Builder: add text content.
    pub fn with_text(mut self, text: impl Into<String>) -> Self {
        self.children.push(Node::Text(text.into()));
        self
    }

    /// Whether this element is called `name`, compared by local name when
    /// `name` has no prefix.
    pub fn is(&self, name: &str) -> bool {
        if name.contains(':') { self.name == name } else { local(&self.name) == name }
    }

    pub fn attr(&self, key: &str) -> Option<&str> {
        self.attrs.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }

    pub fn attr_i64(&self, key: &str) -> Option<i64> {
        self.attr(key).and_then(|v| v.trim().parse().ok())
    }

    /// An `xsd:boolean` attribute.
    pub fn attr_bool(&self, key: &str) -> Option<bool> {
        self.attr(key).map(|v| matches!(v.trim(), "1" | "true"))
    }

    /// Set an attribute, in place when it is already there so the order of
    /// attributes does not change.
    pub fn set_attr(&mut self, key: &str, value: impl Into<String>) {
        let value = value.into();
        match self.attrs.iter_mut().find(|(k, _)| k == key) {
            Some(slot) => slot.1 = value,
            None => self.attrs.push((key.to_string(), value)),
        }
    }

    pub fn remove_attr(&mut self, key: &str) {
        self.attrs.retain(|(k, _)| k != key);
    }

    /// Set an attribute when `value` is `Some`, remove it when `None`.
    pub fn put_attr(&mut self, key: &str, value: Option<String>) {
        match value {
            Some(value) => self.set_attr(key, value),
            None => self.remove_attr(key),
        }
    }

    pub fn elements(&self) -> impl Iterator<Item = &Element> {
        self.children.iter().filter_map(|node| match node {
            Node::Element(e) => Some(e),
            _ => None,
        })
    }

    pub fn elements_mut(&mut self) -> impl Iterator<Item = &mut Element> {
        self.children.iter_mut().filter_map(|node| match node {
            Node::Element(e) => Some(e),
            _ => None,
        })
    }

    pub fn child(&self, name: &str) -> Option<&Element> {
        self.elements().find(|e| e.is(name))
    }

    pub fn child_mut(&mut self, name: &str) -> Option<&mut Element> {
        self.elements_mut().find(|e| e.is(name))
    }

    /// The element at the end of a path of child names.
    pub fn find(&self, path: &[&str]) -> Option<&Element> {
        path.iter().try_fold(self, |at, name| at.child(name))
    }

    pub fn children_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Element> + 'a {
        self.elements().filter(move |e| e.is(name))
    }

    /// Remove every child called any of `names`.
    pub fn remove_children(&mut self, names: &[&str]) {
        self.children.retain(|node| match node {
            Node::Element(e) => !names.iter().any(|name| e.is(name)),
            _ => true,
        });
    }

    /// Put `child` in, replacing any child with the same local name, at the
    /// place `order` gives it. `order` lists the local names this element's
    /// schema allows, in the order it requires them; a child whose name is
    /// not listed keeps its place relative to the ones before it.
    pub fn set_child(&mut self, child: Element, order: &[&str]) {
        let name = local(&child.name).to_string();
        if let Some(slot) = self.children.iter_mut().find_map(|node| match node {
            Node::Element(e) if local(&e.name) == name => Some(e),
            _ => None,
        }) {
            *slot = child;
            return;
        }
        let rank = |n: &str| order.iter().position(|o| *o == n);
        let wanted = rank(&name).unwrap_or(usize::MAX);
        // Before the first element that has to come after it.
        let at = self.children.iter().position(|node| match node {
            Node::Element(e) => rank(local(&e.name)).is_some_and(|r| r > wanted),
            _ => false,
        });
        match at {
            Some(at) => self.children.insert(at, Node::Element(child)),
            None => self.children.push(Node::Element(child)),
        }
    }

    /// Get the child called `name`, making an empty one at its schema place
    /// first when there is none.
    pub fn ensure_child(&mut self, name: &str, order: &[&str]) -> &mut Element {
        if self.child(name).is_none() {
            self.set_child(Element::new(name), order);
        }
        self.child_mut(name).expect("just put in")
    }

    /// All the character data inside this element, in document order.
    pub fn text(&self) -> String {
        let mut out = String::new();
        for node in &self.children {
            match node {
                Node::Text(t) => out.push_str(t),
                Node::Element(e) => out.push_str(&e.text()),
                Node::Raw(_) => {}
            }
        }
        out
    }

    /// Write this element as XML.
    pub fn write(&self, out: &mut String) {
        out.push('<');
        out.push_str(&self.name);
        for (key, value) in &self.attrs {
            let _ = write!(out, " {key}=\"{}\"", escape(value, true));
        }
        if self.children.is_empty() {
            out.push_str("/>");
            return;
        }
        out.push('>');
        for node in &self.children {
            match node {
                Node::Element(e) => e.write(out),
                Node::Text(t) => out.push_str(&escape(t, false)),
                Node::Raw(r) => out.push_str(r),
            }
        }
        out.push_str("</");
        out.push_str(&self.name);
        out.push('>');
    }

    pub fn to_xml(&self) -> String {
        let mut out = String::new();
        self.write(&mut out);
        out
    }
}

impl Document {
    pub fn new(root: Element) -> Self {
        Self { declaration: Some(STANDALONE.to_string()), root }
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = String::new();
        if let Some(decl) = &self.declaration {
            out.push_str(decl);
            // The declaration sits on its own line in what Office writes.
            out.push_str("\r\n");
        }
        self.root.write(&mut out);
        out.into_bytes()
    }
}

/// The declaration Office writes at the top of every part.
pub const STANDALONE: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;

/// Escape character data, or an attribute value when `attr`.
pub fn escape(text: &str, attr: bool) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if attr => out.push_str("&quot;"),
            '\n' if attr => out.push_str("&#10;"),
            '\t' if attr => out.push_str("&#9;"),
            '\r' => out.push_str("&#13;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Resolve the five predefined entities and character references.
pub fn unescape(text: &str) -> String {
    if !text.contains('&') {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        match rest.find(';') {
            Some(end) => {
                match entity(&rest[1..end]) {
                    Some(ch) => out.push(ch),
                    None => out.push_str(&rest[..=end]),
                }
                rest = &rest[end + 1..];
            }
            None => {
                out.push_str(rest);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

fn entity(name: &str) -> Option<char> {
    match name {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        _ => {
            let number = name.strip_prefix('#')?;
            let code = match number.strip_prefix('x').or_else(|| number.strip_prefix('X')) {
                Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                None => number.parse().ok()?,
            };
            char::from_u32(code)
        }
    }
}

/// Why a part could not be read as XML.
#[derive(Debug, Clone, PartialEq)]
pub struct XmlError(pub String);

impl std::fmt::Display for XmlError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// Parse a part.
pub fn parse(bytes: &[u8]) -> Result<Document, XmlError> {
    // A byte order mark is legal at the start of a part and means nothing.
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let text = std::str::from_utf8(bytes).map_err(|_| XmlError("the part is not UTF-8".into()))?;
    let mut reader = Reader::from_str(text);
    reader.config_mut().trim_text(false);

    let mut declaration = None;
    let mut stack: Vec<Element> = Vec::new();
    let mut root: Option<Element> = None;

    let push = |stack: &mut Vec<Element>, root: &mut Option<Element>, node: Node| match stack.last_mut() {
        Some(parent) => parent.children.push(node),
        // Text and comments outside the root are whitespace and noise.
        None => {
            if let Node::Element(e) = node {
                *root = Some(e);
            }
        }
    };

    loop {
        let event = reader.read_event().map_err(|e| XmlError(format!("bad XML at {}: {e}", reader.buffer_position())))?;
        match event {
            Event::Decl(decl) => {
                declaration = Some(format!("<?{}?>", &*decl));
            }
            Event::Start(start) => {
                stack.push(start_element(&start)?);
            }
            Event::Empty(start) => {
                let element = start_element(&start)?;
                push(&mut stack, &mut root, Node::Element(element));
            }
            Event::End(_) => {
                let element = stack.pop().ok_or_else(|| XmlError("an end tag with no start".into()))?;
                push(&mut stack, &mut root, Node::Element(element));
            }
            Event::Text(text) => {
                if let Some(parent) = stack.last_mut() {
                    append_text(parent, &unescape(&text.xml10_content()));
                }
            }
            Event::GeneralRef(reference) => {
                if let Some(parent) = stack.last_mut() {
                    let resolved = entity(&reference).map(String::from).unwrap_or_else(|| format!("&{};", &*reference));
                    append_text(parent, &resolved);
                }
            }
            Event::CData(data) => {
                let raw = format!("<![CDATA[{}]]>", &*data);
                push(&mut stack, &mut root, Node::Raw(raw));
            }
            Event::Comment(comment) => {
                let raw = format!("<!--{}-->", &*comment);
                push(&mut stack, &mut root, Node::Raw(raw));
            }
            Event::PI(pi) => {
                let raw = format!("<?{}?>", &*pi);
                push(&mut stack, &mut root, Node::Raw(raw));
            }
            Event::DocType(_) => {}
            Event::Eof => break,
        }
    }
    let root = root.ok_or_else(|| XmlError("the part has no root element".into()))?;
    Ok(Document { declaration, root })
}

/// Text arrives in pieces around entity references; keep it as one node.
fn append_text(parent: &mut Element, text: &str) {
    if let Some(Node::Text(last)) = parent.children.last_mut() {
        last.push_str(text);
    } else {
        parent.children.push(Node::Text(text.to_string()));
    }
}

fn start_element(start: &quick_xml::events::BytesStart<'_>) -> Result<Element, XmlError> {
    let name = start.name().as_ref().to_string();
    let mut attrs = Vec::new();
    for attr in start.attributes().with_checks(false) {
        let attr = attr.map_err(|e| XmlError(format!("bad attribute in <{name}>: {e}")))?;
        attrs.push((attr.key.as_ref().to_string(), unescape(&attr.value)));
    }
    Ok(Element { name, attrs, children: Vec::new() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_reads_and_writes_back_the_same() {
        let source = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n\
            <p:sld xmlns:a=\"a\" xmlns:p=\"p\"><p:cSld><!-- kept --><a:t>Tom &amp; Jerry &lt;3</a:t>\
            <a:x val=\"&quot;q&quot;\"/></p:cSld></p:sld>";
        let doc = parse(source.as_bytes()).unwrap();
        assert_eq!(String::from_utf8(doc.to_bytes()).unwrap(), source);
        assert_eq!(doc.root.find(&["cSld", "t"]).unwrap().text(), "Tom & Jerry <3");
        assert_eq!(doc.root.find(&["p:cSld", "a:x"]).unwrap().attr("val"), Some("\"q\""));
    }

    #[test]
    fn a_child_goes_where_the_schema_wants_it() {
        let order = ["xfrm", "prstGeom", "solidFill", "ln", "extLst"];
        let mut sp_pr = Element::new("p:spPr").with_child(Element::new("a:xfrm")).with_child(Element::new("a:ln"));
        sp_pr.set_child(Element::new("a:solidFill"), &order);
        sp_pr.set_child(Element::new("a:prstGeom").with_attr("prst", "rect"), &order);
        let names: Vec<&str> = sp_pr.elements().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["a:xfrm", "a:prstGeom", "a:solidFill", "a:ln"]);
        sp_pr.set_child(Element::new("a:prstGeom").with_attr("prst", "ellipse"), &order);
        assert_eq!(sp_pr.child("prstGeom").unwrap().attr("prst"), Some("ellipse"));
        assert_eq!(sp_pr.elements().count(), 4);
    }

    #[test]
    fn entities_and_character_references_are_resolved() {
        assert_eq!(unescape("a&#x41;&#66;&amp;&bogus;"), "aAB&&bogus;");
        assert_eq!(escape("a<\"b\"&\n", true), "a&lt;&quot;b&quot;&amp;&#10;");
    }
}
