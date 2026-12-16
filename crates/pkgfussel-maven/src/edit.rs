//! Changes to a pom.xml in place: only the bytes that change, so layout and comments stay.

use crate::pom::{self, Model};
use pkgfussel_core::{Error, Result};
use roxmltree::{Document, Node};
use std::ops::Range;
use std::path::{Path, PathBuf};

/// Where the version of a dependency is written: the file and the bytes of the text to replace.
#[derive(Debug, PartialEq)]
pub enum Site {
    /// Text between `<version>` and `</version>`, or between the tags of a property.
    Text { file: PathBuf, range: Range<usize>, current: String, what: String },
    /// The dependency has no version and none a pom on disk manages: one goes in after `<artifactId>`.
    Insert { file: PathBuf, at: usize, indent: String, what: String },
}

fn element<'a>(node: Node<'a, 'a>, name: &str) -> Option<Node<'a, 'a>> {
    node.children().find(|c| c.is_element() && c.tag_name().name() == name)
}

fn content(node: Node) -> String {
    node.text().unwrap_or("").trim().to_owned()
}

/// The bytes inside an element, for an empty one the place between its tags.
fn inner(text: &str, node: Node) -> Range<usize> {
    if let Some(t) = node.first_child().filter(|c| c.is_text()) {
        let r = t.range();
        let raw = &text[r.clone()];
        let start = r.start + (raw.len() - raw.trim_start().len());
        return start..start + raw.trim().len();
    }
    let r = node.range();
    let open = text[r.clone()].find('>').map_or(r.end, |i| r.start + i + 1);
    open..open
}

fn indent_before(text: &str, at: usize) -> String {
    let line = text[..at].rfind('\n').map_or(0, |i| i + 1);
    text[line..at].chars().take_while(|c| c.is_whitespace()).collect()
}

/// The `<dependency>` of `name` in `<dependencies>` of `parent`, with `${…}` filled in by `model`.
fn dependency<'a>(model: &Model, parent: Node<'a, 'a>, name: &str) -> Option<Node<'a, 'a>> {
    element(parent, "dependencies")?.children().filter(|c| c.has_tag_name("dependency")).find(|d| {
        let part = |key: &str| element(*d, key).map(|n| model.resolve(&content(n))).unwrap_or_default();
        format!("{}:{}", part("groupId"), part("artifactId")) == name
    })
}

fn read(file: &Path) -> Result<String> {
    std::fs::read_to_string(file).map_err(|e| Error::not_found(format!("{}: {e}", file.display())))
}

fn in_local_repository(file: &Path) -> bool {
    pom::local_repository().is_some_and(|repo| file.starts_with(repo))
}

/// Where `${property}` is defined: the nearest pom of `model` that has it.
fn property_site(model: &Model, property: &str) -> Result<Site> {
    for pom in &model.chain {
        let text = read(&pom.file)?;
        let doc = Document::parse(&text).map_err(|e| Error::invalid(e.to_string()))?;
        let Some(node) = element(doc.root_element(), "properties").and_then(|p| element(p, property)) else { continue };
        if in_local_repository(&pom.file) {
            return Err(Error::unsupported(format!(
                "${{{property}}} is set in {}, which is not part of this project; set it in pom.xml to change it",
                pom.artifact
            )));
        }
        return Ok(Site::Text {
            file: pom.file.clone(),
            range: inner(&text, node),
            current: content(node),
            what: format!("set the property {property}"),
        });
    }
    Err(Error::not_found(format!("No pom of this project defines ${{{property}}}")))
}

/// The text of a `<version>`, or of the property it names when it is just `${property}`.
fn version_site(model: &Model, file: &Path, text: &str, version: Node, name: &str) -> Result<Site> {
    let value = content(version);
    if let Some(property) = value.strip_prefix("${").and_then(|v| v.strip_suffix('}'))
        && !property.starts_with("project.")
        && !property.contains("${")
    {
        return property_site(model, property);
    }
    Ok(Site::Text {
        file: file.to_owned(),
        range: inner(text, version),
        current: value,
        what: format!("set the version of {name}"),
    })
}

/// Where the version of the dependency `name` of the module pom `file` is written.
pub fn site(file: &Path, name: &str) -> Result<Site> {
    let model = Model::load(file)?;
    let text = read(file)?;
    let doc = Document::parse(&text).map_err(|e| Error::invalid(e.to_string()))?;
    let dep = dependency(&model, doc.root_element(), name)
        .ok_or_else(|| Error::not_found(format!("{name} is not a dependency in {}", file.display())))?;
    if let Some(version) = element(dep, "version") {
        return version_site(&model, file, &text, version, name);
    }
    // Managed: the nearest pom of the project that manages it, else a version of its own here.
    for pom in model.chain.iter().filter(|p| !in_local_repository(&p.file)) {
        let other = read(&pom.file)?;
        let doc = Document::parse(&other).map_err(|e| Error::invalid(e.to_string()))?;
        let managed = element(doc.root_element(), "dependencyManagement").and_then(|m| dependency(&model, m, name));
        if let Some(version) = managed.and_then(|m| element(m, "version")) {
            return version_site(&model, &pom.file, &other, version, name);
        }
    }
    let after = element(dep, "artifactId").map_or(dep.range().start, |a| a.range().end);
    let indent = element(dep, "artifactId").map(|a| indent_before(&text, a.range().start)).unwrap_or_default();
    Ok(Site::Insert { file: file.to_owned(), at: after, indent, what: format!("give {name} a version of its own") })
}

/// `text` with a `<dependency>` for `name` added to the project's `<dependencies>`.
pub fn add(text: &str, name: &str, version: &str, scope: Option<&str>, optional: bool) -> Result<String> {
    let (group, artifact) =
        name.split_once(':').ok_or_else(|| Error::invalid(format!("{name} is not groupId:artifactId")))?;
    let doc = Document::parse(text).map_err(|e| Error::invalid(e.to_string()))?;
    let project = doc.root_element();
    // The indent of one level, from the project's own children.
    let unit = project
        .children()
        .find(|c| c.is_element())
        .map(|c| indent_before(text, c.range().start))
        .filter(|i| !i.is_empty())
        .unwrap_or_else(|| "  ".to_owned());
    let entry = |base: &str| {
        let inner = format!("{base}{unit}");
        let mut lines = vec![
            format!("{base}<dependency>"),
            format!("{inner}<groupId>{group}</groupId>"),
            format!("{inner}<artifactId>{artifact}</artifactId>"),
            format!("{inner}<version>{version}</version>"),
        ];
        if let Some(scope) = scope {
            lines.push(format!("{inner}<scope>{scope}</scope>"));
        }
        if optional {
            lines.push(format!("{inner}<optional>true</optional>"));
        }
        lines.push(format!("{base}</dependency>"));
        lines.join("\n")
    };
    if let Some(list) = element(project, "dependencies") {
        let end = list.range().end;
        let close = text[..end].rfind("</").unwrap_or(end);
        let base = format!("{}{unit}", indent_before(text, list.range().start));
        let line = text[..close].rfind('\n').map_or(close, |i| i + 1);
        let at = if text[line..close].trim().is_empty() { line } else { close };
        return Ok(format!("{}{}\n{}", &text[..at], entry(&base), &text[at..]));
    }
    let close = text.rfind("</project>").ok_or_else(|| Error::invalid("pom.xml has no </project>"))?;
    let block = format!("{unit}<dependencies>\n{}\n{unit}</dependencies>\n", entry(&format!("{unit}{unit}")));
    let line = text[..close].rfind('\n').map_or(close, |i| i + 1);
    Ok(format!("{}{block}{}", &text[..line], &text[line..]))
}

/// `text` without the `<dependency>` elements of `names` in the project's `<dependencies>`.
pub fn remove(file: &Path, text: &str, names: &[String]) -> Result<(String, usize)> {
    let model = Model::load(file)?;
    let doc = Document::parse(text).map_err(|e| Error::invalid(e.to_string()))?;
    let Some(list) = element(doc.root_element(), "dependencies") else { return Ok((text.to_owned(), 0)) };
    let mut cut: Vec<Range<usize>> = list
        .children()
        .filter(|d| d.has_tag_name("dependency"))
        .filter(|d| {
            let part = |key: &str| element(*d, key).map(|n| model.resolve(&content(n))).unwrap_or_default();
            names.contains(&format!("{}:{}", part("groupId"), part("artifactId")))
        })
        .map(|d| {
            // The whole lines it takes, so no empty line stays behind.
            let r = d.range();
            let start =
                text[..r.start].rfind('\n').filter(|&i| text[i + 1..r.start].trim().is_empty()).unwrap_or(r.start);
            start..r.end
        })
        .collect();
    let count = cut.len();
    cut.sort_by_key(|r| std::cmp::Reverse(r.start));
    let mut out = text.to_owned();
    for r in cut {
        out.replace_range(r, "");
    }
    Ok((out, count))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PARENT: &str = r#"<project>
  <groupId>org.demo</groupId>
  <artifactId>shop</artifactId>
  <version>1.0</version>
  <properties>
    <jackson.version>2.18.0</jackson.version>
  </properties>
  <dependencyManagement>
    <dependencies>
      <dependency>
        <groupId>com.fasterxml.jackson.core</groupId>
        <artifactId>jackson-databind</artifactId>
        <version>${jackson.version}</version>
      </dependency>
      <dependency>
        <groupId>org.junit.jupiter</groupId>
        <artifactId>junit-jupiter</artifactId>
        <version>5.10.2</version>
      </dependency>
    </dependencies>
  </dependencyManagement>
</project>
"#;

    const APP: &str = r#"<project>
  <parent>
    <groupId>org.demo</groupId>
    <artifactId>shop</artifactId>
    <version>1.0</version>
  </parent>
  <artifactId>app</artifactId>
  <!-- keep me -->
  <dependencies>
    <dependency>
      <groupId>com.google.guava</groupId>
      <artifactId>guava</artifactId>
      <version>31.0-jre</version>
    </dependency>
    <dependency>
      <groupId>com.fasterxml.jackson.core</groupId>
      <artifactId>jackson-databind</artifactId>
    </dependency>
    <dependency>
      <groupId>org.junit.jupiter</groupId>
      <artifactId>junit-jupiter</artifactId>
      <scope>test</scope>
    </dependency>
    <dependency>
      <groupId>org.slf4j</groupId>
      <artifactId>slf4j-api</artifactId>
    </dependency>
  </dependencies>
</project>
"#;

    fn project() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("app")).unwrap();
        let (parent, app) = (dir.path().join("pom.xml"), dir.path().join("app/pom.xml"));
        std::fs::write(&parent, PARENT).unwrap();
        std::fs::write(&app, APP).unwrap();
        (dir, parent, app)
    }

    /// Applies one site with `value` to `text`, the content of the site's file.
    fn apply(text: &str, site: &Site, value: &str) -> String {
        match site {
            Site::Text { range, .. } => format!("{}{value}{}", &text[..range.start], &text[range.end..]),
            Site::Insert { at, indent, .. } => {
                format!("{}\n{indent}<version>{value}</version>{}", &text[..*at], &text[*at..])
            }
        }
    }

    fn changed(site: &Site, value: &str) -> String {
        let file = match site {
            Site::Text { file, .. } | Site::Insert { file, .. } => file,
        };
        apply(&std::fs::read_to_string(file).unwrap(), site, value)
    }

    #[test]
    fn versions_where_they_are_written() {
        let (_dir, parent, app) = project();
        // Its own version.
        let own = site(&app, "com.google.guava:guava").unwrap();
        assert!(changed(&own, "33.0.0-jre").contains("<version>33.0.0-jre</version>"));
        assert!(changed(&own, "33.0.0-jre").contains("<!-- keep me -->"));
        // Managed through a property of the parent.
        let managed = site(&app, "com.fasterxml.jackson.core:jackson-databind").unwrap();
        assert!(matches!(&managed, Site::Text { file, current, .. } if *file == parent && current == "2.18.0"));
        assert!(changed(&managed, "2.19.0").contains("<jackson.version>2.19.0</jackson.version>"));
        // Managed with a plain version in the parent.
        let junit = site(&app, "org.junit.jupiter:junit-jupiter").unwrap();
        assert!(changed(&junit, "5.11.0").contains(
            "<version>5.11.0</version>\n      </dependency>\n    </dependencies>\n  </dependencyManagement>"
        ));
        // Managed nowhere on disk: it gets a version of its own.
        let slf4j = site(&app, "org.slf4j:slf4j-api").unwrap();
        assert!(
            changed(&slf4j, "2.0.17")
                .contains("<artifactId>slf4j-api</artifactId>\n      <version>2.0.17</version>\n    </dependency>")
        );
    }

    #[test]
    fn add_and_remove() {
        let (_dir, _parent, app) = project();
        let text = std::fs::read_to_string(&app).unwrap();
        let added = add(&text, "org.apache.commons:commons-lang3", "3.14.0", Some("test"), false).unwrap();
        assert!(added.contains(
            "    </dependency>\n    <dependency>\n      <groupId>org.apache.commons</groupId>\n      <artifactId>commons-lang3</artifactId>\n      <version>3.14.0</version>\n      <scope>test</scope>\n    </dependency>\n  </dependencies>"
        ));
        let (removed, count) =
            remove(&app, &added, &["com.google.guava:guava".into(), "org.apache.commons:commons-lang3".into()])
                .unwrap();
        assert_eq!(count, 2);
        assert!(!removed.contains("guava") && !removed.contains("commons-lang3"));
        assert!(
            removed.contains("  <dependencies>\n    <dependency>\n      <groupId>com.fasterxml.jackson.core</groupId>")
        );

        let bare = "<project>\n  <artifactId>x</artifactId>\n</project>\n";
        let added = add(bare, "a.b:c", "1.0", None, true).unwrap();
        assert_eq!(
            added,
            "<project>\n  <artifactId>x</artifactId>\n  <dependencies>\n    <dependency>\n      <groupId>a.b</groupId>\n      <artifactId>c</artifactId>\n      <version>1.0</version>\n      <optional>true</optional>\n    </dependency>\n  </dependencies>\n</project>\n"
        );
    }
}
