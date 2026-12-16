//! XML config files like Maven's settings.xml. The top-level elements are the settings; a list
//! of items with an `<id>`, like `<servers>`, shows each field of each item as its own setting,
//! e.g. `servers.company.username`. Anything deeper is changed as text.

use crate::{ConfigEntry, ConfigValue, Error, Result};
use roxmltree::{Document, Node};
use std::ops::Range;

const NEW_FILE: &str = "<settings xmlns=\"http://maven.apache.org/SETTINGS/1.2.0\">\n</settings>\n";

fn parse(text: &str) -> Result<Document<'_>> {
    Document::parse(text).map_err(|e| Error::invalid(format!("Not valid XML: {e}")))
}

fn elements<'a>(node: Node<'a, 'a>) -> impl Iterator<Item = Node<'a, 'a>> {
    node.children().filter(Node::is_element)
}

fn name<'a>(node: Node<'a, '_>) -> &'a str {
    node.tag_name().name()
}

fn child<'a>(node: Node<'a, 'a>, tag: &str) -> Option<Node<'a, 'a>> {
    elements(node).find(|c| name(*c) == tag)
}

fn is_text(node: Node) -> bool {
    elements(node).next().is_none()
}

fn content(node: Node) -> String {
    node.text().unwrap_or("").trim().to_owned()
}

/// The text items of a list like `<activeProfiles>`: children of one name, text only.
fn list_items(node: Node) -> Option<Vec<String>> {
    let items: Vec<Node> = elements(node).collect();
    let first = name(*items.first()?);
    items.iter().all(|i| name(*i) == first && is_text(*i)).then(|| items.iter().map(|i| content(*i)).collect())
}

/// Whether `node` is a list of items with an `<id>`, like `<servers>`.
fn keyed(node: Node) -> bool {
    let items: Vec<Node> = elements(node).collect();
    !items.is_empty() && items.iter().all(|i| name(*i) == name(items[0]) && child(*i, "id").is_some())
}

fn item<'a>(list: Node<'a, 'a>, id: &str) -> Option<Node<'a, 'a>> {
    elements(list).find(|i| child(*i, "id").is_some_and(|n| content(n) == id))
}

pub fn read(text: &str) -> Result<Vec<ConfigEntry>> {
    if text.trim().is_empty() {
        return Ok(Vec::new());
    }
    let doc = parse(text)?;
    let mut out = Vec::new();
    let entry = |key: Vec<String>, value| ConfigEntry { key, value, comment: None };
    let complex = |node: Node| ConfigValue::Complex { text: text[node.range()].to_owned() };
    for node in elements(doc.root_element()) {
        let tag = name(node).to_owned();
        if is_text(node) {
            out.push(entry(vec![tag], ConfigValue::Text { value: content(node) }));
        } else if keyed(node) {
            for item in elements(node) {
                let id = content(child(item, "id").expect("keyed"));
                for field in elements(item).filter(|f| name(*f) != "id") {
                    let value =
                        if is_text(field) { ConfigValue::Text { value: content(field) } } else { complex(field) };
                    out.push(entry(vec![tag.clone(), id.clone(), name(field).to_owned()], value));
                }
            }
        } else if let Some(items) = list_items(node) {
            out.push(entry(vec![tag], ConfigValue::List { items }));
        } else {
            out.push(entry(vec![tag], complex(node)));
        }
    }
    Ok(out)
}

fn escape(value: &str) -> String {
    value.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn indent_at(text: &str, at: usize) -> String {
    let line = text[..at].rfind('\n').map_or(0, |i| i + 1);
    text[line..at].chars().take_while(|c| c.is_whitespace()).collect()
}

/// The indent of one level, from the root's first child.
fn unit(text: &str, root: Node) -> String {
    elements(root)
        .next()
        .map(|c| indent_at(text, c.range().start))
        .filter(|i| !i.is_empty())
        .unwrap_or_else(|| "  ".into())
}

fn splice(text: &str, range: Range<usize>, with: &str) -> String {
    format!("{}{with}{}", &text[..range.start], &text[range.end..])
}

/// The text of an element, or the place between its tags when it is empty.
fn inner(text: &str, node: Node) -> Range<usize> {
    if let Some(t) = node.first_child().filter(|c| c.is_text() && node.children().count() == 1) {
        let r = t.range();
        let raw = &text[r.clone()];
        let start = r.start + (raw.len() - raw.trim_start().len());
        return start..start + raw.trim().len();
    }
    let r = node.range();
    if text[r.clone()].ends_with("/>") {
        return r;
    }
    let open = text[r.clone()].find('>').map_or(r.end, |i| r.start + i + 1);
    let close = text[..r.end].rfind("</").unwrap_or(r.end);
    open..close
}

/// `text` with `node` gone, with its line when it has one of its own.
fn remove(text: &str, node: Node) -> String {
    let r = node.range();
    let start = text[..r.start].rfind('\n').filter(|&i| text[i + 1..r.start].trim().is_empty()).unwrap_or(r.start);
    splice(text, start..r.end, "")
}

/// `text` with `block(indent)` as the last child of `parent`; `block` gets the indent of its own
/// line and leaves it off its first line.
fn append(text: &str, parent: Node, unit: &str, block: impl Fn(&str) -> String) -> String {
    let base = indent_at(text, parent.range().start);
    let indent = format!("{base}{unit}");
    let r = parent.range();
    if text[r.clone()].ends_with("/>") {
        let tag = name(parent);
        return splice(text, r, &format!("<{tag}>\n{indent}{}\n{base}</{tag}>", block(&indent)));
    }
    let close = text[..r.end].rfind("</").unwrap_or(r.end);
    let line = text[..close].rfind('\n').map_or(0, |i| i + 1);
    if text[line..close].trim().is_empty() {
        splice(text, line..line, &format!("{indent}{}\n", block(&indent)))
    } else {
        splice(text, close..close, &format!("\n{indent}{}\n{base}", block(&indent)))
    }
}

fn list_block(tag: &str, item: &str, items: &[String], unit: &str) -> impl Fn(&str) -> String {
    let (tag, item, unit) = (tag.to_owned(), item.to_owned(), unit.to_owned());
    let items = items.to_vec();
    move |indent: &str| {
        let lines: Vec<String> =
            items.iter().map(|v| format!("{indent}{unit}<{item}>{}</{item}>", escape(v))).collect();
        format!("<{tag}>\n{}\n{indent}</{tag}>", lines.join("\n"))
    }
}

/// `profiles` → `profile`, `proxies` → `proxy`.
fn singular(list: &str) -> String {
    list.strip_suffix("ies")
        .map(|s| format!("{s}y"))
        .or_else(|| list.strip_suffix('s').map(str::to_owned))
        .unwrap_or_else(|| format!("{list}Item"))
}

pub fn set(text: &str, key: &[String], value: Option<&ConfigValue>) -> Result<String> {
    let start = if text.trim().is_empty() { NEW_FILE } else { text };
    let doc = parse(start)?;
    let root = doc.root_element();
    let unit = unit(start, root);
    let text = start;
    match key {
        [tag] => {
            let found = child(root, tag);
            Ok(match (value, found) {
                (None, Some(node)) => remove(text, node),
                (None, None) => text.to_owned(),
                (Some(ConfigValue::Text { value }), Some(node)) if is_text(node) => {
                    splice(text, inner(text, node), &escape(value))
                }
                (Some(ConfigValue::Text { value }), None) => {
                    append(text, root, &unit, |_| format!("<{tag}>{}</{tag}>", escape(value)))
                }
                (Some(ConfigValue::List { items }), found) => {
                    let item =
                        found.and_then(|n| elements(n).next()).map_or_else(|| singular(tag), |i| name(i).to_owned());
                    let block = list_block(tag, &item, items, &unit);
                    match found {
                        Some(node) => splice(text, node.range(), &block(&indent_at(text, node.range().start))),
                        None => append(text, root, &unit, block),
                    }
                }
                _ => return Err(Error::invalid(format!("{tag} is nested; change it as text"))),
            })
        }
        [list, id, field] => {
            let Some(ConfigValue::Text { value }) = value else {
                return match value {
                    None => Ok(remove_field(text, root, list, id, field)),
                    Some(_) => Err(Error::invalid(format!("{list}.{id}.{field} takes a single value"))),
                };
            };
            let value = escape(value);
            let field_line = |indent: &str| format!("{indent}<{field}>{value}</{field}>");
            let item_block = |item_tag: String| {
                let (unit, id, field_line) = (unit.clone(), escape(id), &field_line);
                move |indent: &str| {
                    let inner = format!("{indent}{unit}");
                    format!("<{item_tag}>\n{inner}<id>{id}</id>\n{}\n{indent}</{item_tag}>", field_line(&inner))
                }
            };
            Ok(match child(root, list) {
                None => {
                    let item_tag = singular(list);
                    let make = item_block(item_tag);
                    append(text, root, &unit, |indent| {
                        format!("<{list}>\n{indent}{unit}{}\n{indent}</{list}>", make(&format!("{indent}{unit}")))
                    })
                }
                Some(node) => match item(node, id) {
                    None => {
                        let item_tag = elements(node).next().map_or_else(|| singular(list), |i| name(i).to_owned());
                        append(text, node, &unit, item_block(item_tag))
                    }
                    Some(found) => match child(found, field) {
                        Some(f) if is_text(f) => splice(text, inner(text, f), &value),
                        Some(_) => {
                            return Err(Error::invalid(format!("{list}.{id}.{field} is nested; change it as text")));
                        }
                        None => append(text, found, &unit, |_| format!("<{field}>{value}</{field}>")),
                    },
                },
            })
        }
        _ => Err(Error::invalid("XML settings are a name, or list.id.field")),
    }
}

/// Without the field; an item left with its id alone goes, and so does a list left empty.
fn remove_field(text: &str, root: Node, list: &str, id: &str, field: &str) -> String {
    let Some(list_node) = child(root, list) else { return text.to_owned() };
    let Some(found) = item(list_node, id) else { return text.to_owned() };
    let Some(f) = child(found, field) else { return text.to_owned() };
    if elements(found).any(|c| name(c) != "id" && c != f) {
        remove(text, f)
    } else if elements(list_node).count() > 1 {
        remove(text, found)
    } else {
        remove(text, list_node)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SETTINGS: &str = "<settings>
  <!-- keep me -->
  <offline>false</offline>
  <servers>
    <server>
      <id>company</id>
      <username>ci</username>
      <password>${env.TOKEN}</password>
    </server>
  </servers>
  <activeProfiles>
    <activeProfile>company</activeProfile>
  </activeProfiles>
  <profiles>
    <profile><id>company</id><repositories><repository><id>c</id><url>https://x</url></repository></repositories></profile>
  </profiles>
</settings>
";

    fn k(parts: &[&str]) -> Vec<String> {
        parts.iter().map(|p| (*p).to_owned()).collect()
    }

    fn text(v: &str) -> ConfigValue {
        ConfigValue::Text { value: v.into() }
    }

    #[test]
    fn read_flat_lists_and_items() {
        let entries = read(SETTINGS).unwrap();
        let keys: Vec<String> = entries.iter().map(|e| e.key.join(".")).collect();
        assert_eq!(
            keys,
            [
                "offline",
                "servers.company.username",
                "servers.company.password",
                "activeProfiles",
                "profiles.company.repositories"
            ]
        );
        assert_eq!(entries[3].value, ConfigValue::List { items: vec!["company".into()] });
        assert!(matches!(&entries[4].value, ConfigValue::Complex { .. }));
    }

    #[test]
    fn set_in_place() {
        let out = set(SETTINGS, &k(&["offline"]), Some(&text("true"))).unwrap();
        assert!(out.contains("  <!-- keep me -->\n  <offline>true</offline>\n"));
        let out = set(&out, &k(&["interactiveMode"]), Some(&text("a & b"))).unwrap();
        assert!(out.contains("  </profiles>\n  <interactiveMode>a &amp; b</interactiveMode>\n</settings>"));
        let out = set(&out, &k(&["servers", "company", "password"]), Some(&text("${env.OTHER}"))).unwrap();
        assert!(out.contains("<password>${env.OTHER}</password>"));
        let out = set(&out, &k(&["servers", "mirror-login", "username"]), Some(&text("me"))).unwrap();
        assert!(out.contains("    </server>\n    <server>\n      <id>mirror-login</id>\n      <username>me</username>\n    </server>\n  </servers>"));
        let out = set(&out, &k(&["activeProfiles"]), Some(&ConfigValue::List { items: vec!["a".into(), "b".into()] }))
            .unwrap();
        assert!(out.contains("  <activeProfiles>\n    <activeProfile>a</activeProfile>\n    <activeProfile>b</activeProfile>\n  </activeProfiles>"));
        assert!(set(&out, &k(&["profiles"]), Some(&text("x"))).is_err());

        // Removing: a field, then an item down to its id, then the last item takes the list along.
        let out = set(&out, &k(&["servers", "company", "password"]), None).unwrap();
        assert!(!out.contains("<password>"));
        let out = set(&out, &k(&["servers", "company", "username"]), None).unwrap();
        assert!(!out.contains("<id>company</id>\n      <username>") && out.contains("mirror-login"));
        let out = set(&out, &k(&["servers", "mirror-login", "username"]), None).unwrap();
        assert!(!out.contains("<servers>"));
        assert!(out.contains("<!-- keep me -->"));
        assert!(read(&out).is_ok());
    }

    #[test]
    fn a_new_file() {
        let out = set("", &k(&["mirrors", "proxy", "url"]), Some(&text("https://proxy/maven"))).unwrap();
        assert_eq!(
            out,
            "<settings xmlns=\"http://maven.apache.org/SETTINGS/1.2.0\">\n  <mirrors>\n    <mirror>\n      <id>proxy</id>\n      <url>https://proxy/maven</url>\n    </mirror>\n  </mirrors>\n</settings>\n"
        );
    }
}
