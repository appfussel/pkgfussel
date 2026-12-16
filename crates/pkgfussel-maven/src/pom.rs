//! The parts of a pom.xml the app reads, and the model Maven builds from it and its parents.

use pkgfussel_core::{Error, Result};
use roxmltree::{Document, Node};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default)]
pub struct Pom {
    /// The file it was read from.
    pub file: PathBuf,
    pub group: Option<String>,
    pub artifact: String,
    pub version: Option<String>,
    pub name: Option<String>,
    pub description: Option<String>,
    pub parent: Option<Parent>,
    pub properties: Vec<(String, String)>,
    pub dependencies: Vec<Dep>,
    pub managed: Vec<Dep>,
    pub modules: Vec<String>,
    /// `id` and URL of each `<repository>`.
    pub repositories: Vec<(String, String)>,
}

#[derive(Clone, Debug, Default)]
pub struct Parent {
    pub group: String,
    pub artifact: String,
    pub version: String,
    pub relative_path: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Dep {
    pub group: String,
    pub artifact: String,
    pub version: Option<String>,
    pub scope: Option<String>,
    pub optional: bool,
    /// `groupId:artifactId` of what it must not bring along; `*` stands for any.
    pub exclusions: Vec<String>,
}

fn child<'a>(node: Node<'a, 'a>, name: &str) -> Option<Node<'a, 'a>> {
    node.children().find(|c| c.is_element() && c.tag_name().name() == name)
}

fn text(node: Node, name: &str) -> Option<String> {
    child(node, name).and_then(|c| c.text()).map(|t| t.trim().to_owned()).filter(|t| !t.is_empty())
}

fn elements<'a>(node: Node<'a, 'a>, list: &str, item: &str) -> Vec<Node<'a, 'a>> {
    child(node, list)
        .map(|l| l.children().filter(|c| c.is_element() && c.tag_name().name() == item).collect())
        .unwrap_or_default()
}

fn deps(node: Option<Node>) -> Vec<Dep> {
    let Some(node) = node else { return Vec::new() };
    elements(node, "dependencies", "dependency")
        .into_iter()
        .map(|d| Dep {
            group: text(d, "groupId").unwrap_or_default(),
            artifact: text(d, "artifactId").unwrap_or_default(),
            version: text(d, "version"),
            scope: text(d, "scope"),
            optional: text(d, "optional").is_some_and(|o| o == "true"),
            exclusions: elements(d, "exclusions", "exclusion")
                .iter()
                .map(|e| {
                    format!(
                        "{}:{}",
                        text(*e, "groupId").unwrap_or_default(),
                        text(*e, "artifactId").unwrap_or_default()
                    )
                })
                .collect(),
        })
        .collect()
}

impl Pom {
    pub fn parse(text_: &str, file: PathBuf) -> Result<Self> {
        let doc = Document::parse(text_).map_err(|e| Error::invalid(format!("{}: {e}", file.display())))?;
        let project = doc.root_element();
        if project.tag_name().name() != "project" {
            return Err(Error::invalid(format!("{} is no Maven project", file.display())));
        }
        let parent = child(project, "parent").map(|p| Parent {
            group: text(p, "groupId").unwrap_or_default(),
            artifact: text(p, "artifactId").unwrap_or_default(),
            version: text(p, "version").unwrap_or_default(),
            relative_path: child(p, "relativePath").map(|r| r.text().unwrap_or("").trim().to_owned()),
        });
        let properties = child(project, "properties")
            .map(|p| {
                p.children()
                    .filter(|c| c.is_element())
                    .map(|c| (c.tag_name().name().to_owned(), c.text().unwrap_or("").trim().to_owned()))
                    .collect()
            })
            .unwrap_or_default();
        Ok(Self {
            group: text(project, "groupId"),
            artifact: text(project, "artifactId").unwrap_or_default(),
            version: text(project, "version"),
            name: text(project, "name"),
            description: text(project, "description").map(|d| d.split_whitespace().collect::<Vec<_>>().join(" ")),
            parent,
            properties,
            dependencies: deps(Some(project)),
            managed: deps(child(project, "dependencyManagement")),
            modules: elements(project, "modules", "module")
                .iter()
                .filter_map(|m| m.text())
                .map(|m| m.trim().to_owned())
                .collect(),
            repositories: elements(project, "repositories", "repository")
                .iter()
                .filter_map(|r| Some((text(*r, "id").unwrap_or_default(), text(*r, "url")?)))
                .collect(),
            file,
        })
    }

    pub fn read(file: &Path) -> Result<Self> {
        let content =
            std::fs::read_to_string(file).map_err(|e| Error::not_found(format!("{}: {e}", file.display())))?;
        Self::parse(&content, file.to_owned())
    }

    pub fn group_id(&self) -> Option<&str> {
        self.group.as_deref().or(self.parent.as_ref().map(|p| p.group.as_str()))
    }

    pub fn version_text(&self) -> Option<&str> {
        self.version.as_deref().or(self.parent.as_ref().map(|p| p.version.as_str()))
    }
}

/// The local repository Maven downloads to.
pub fn local_repository() -> Option<PathBuf> {
    Some(dirs::home_dir()?.join(".m2/repository"))
}

/// The folder of one version of an artifact in a repository laid out like Maven's.
pub fn artifact_dir(repo: &Path, group: &str, artifact: &str) -> PathBuf {
    group.split('.').fold(repo.to_owned(), |p, part| p.join(part)).join(artifact)
}

/// The pom of `group:artifact:version` in the local repository.
pub fn local_pom(group: &str, artifact: &str, version: &str) -> Option<Pom> {
    let dir = artifact_dir(&local_repository()?, group, artifact).join(version);
    Pom::read(&dir.join(format!("{artifact}-{version}.pom"))).ok()
}

/// Finds the pom of `group:artifact:version` on disk.
pub type Find = fn(&str, &str, &str) -> Option<Pom>;

/// A pom with its parents, nearest first, as far as they are found on disk.
pub struct Model {
    pub chain: Vec<Pom>,
    properties: HashMap<String, String>,
    find: Find,
}

impl Model {
    pub fn load(file: &Path) -> Result<Self> {
        Ok(Self::of(Pom::read(file)?))
    }

    pub fn of(pom: Pom) -> Self {
        Self::of_with(pom, local_pom)
    }

    /// With parents and imported BOMs looked up by `find` instead of in the local repository.
    pub fn of_with(pom: Pom, find: Find) -> Self {
        let mut chain = vec![pom];
        while chain.len() < 16 {
            let last = chain.last().unwrap();
            let Some(parent) = &last.parent else { break };
            let beside = match parent.relative_path.as_deref() {
                Some("") => None,
                Some(path) => last.file.parent().map(|d| d.join(path)),
                None => last.file.parent().map(|d| d.join("../pom.xml")),
            };
            let beside = beside
                .map(|p| if p.is_dir() { p.join("pom.xml") } else { p })
                .map(|p| dunce::canonicalize(&p).unwrap_or(p))
                .and_then(|p| Pom::read(&p).ok())
                .filter(|p| p.artifact == parent.artifact && p.group_id() == Some(parent.group.as_str()));
            match beside.or_else(|| find(&parent.group, &parent.artifact, &parent.version)) {
                Some(found) => chain.push(found),
                None => break,
            }
        }
        // Properties of nearer poms win.
        let mut properties = HashMap::new();
        for pom in chain.iter().rev() {
            properties.extend(pom.properties.iter().cloned());
        }
        let me = &chain[0];
        let project = [
            ("project.groupId", me.group_id()),
            ("project.artifactId", Some(me.artifact.as_str())),
            ("project.version", me.version_text()),
            ("project.parent.version", me.parent.as_ref().map(|p| p.version.as_str())),
            ("project.parent.groupId", me.parent.as_ref().map(|p| p.group.as_str())),
        ];
        for (key, value) in project {
            if let Some(value) = value {
                properties.insert(key.to_owned(), value.to_owned());
                properties.insert(key.replace("project.", "pom."), value.to_owned());
            }
        }
        Self { chain, properties, find }
    }

    /// `text` with its `${…}` filled in from the properties, as far as they are known.
    pub fn resolve(&self, text: &str) -> String {
        let mut out = text.to_owned();
        for _ in 0..8 {
            let Some(start) = out.find("${") else { break };
            let Some(len) = out[start..].find('}') else { break };
            let key = &out[start + 2..start + len];
            let Some(value) = self.properties.get(key) else { break };
            out = format!("{}{value}{}", &out[..start], &out[start + len + 1..]);
        }
        out
    }

    /// Every managed dependency, the nearest declaration first; imported BOMs from the local
    /// repository count where they are imported. Each with the pom that manages it.
    pub fn managed(&self) -> Vec<(Dep, String)> {
        let mut out = Vec::new();
        self.collect_managed(&mut out, 0);
        out
    }

    fn collect_managed(&self, out: &mut Vec<(Dep, String)>, depth: usize) {
        // Like Maven: what the poms manage themselves comes before what imported BOMs manage.
        let mut imports = Vec::new();
        for pom in &self.chain {
            let by = format!("{}:{}", pom.group_id().unwrap_or_default(), pom.artifact);
            for dep in &pom.managed {
                let dep = Dep {
                    group: self.resolve(&dep.group),
                    artifact: self.resolve(&dep.artifact),
                    version: dep.version.as_deref().map(|v| self.resolve(v)),
                    ..dep.clone()
                };
                if dep.scope.as_deref() == Some("import") {
                    imports.push(dep);
                } else {
                    out.push((dep, by.clone()));
                }
            }
        }
        if depth >= 4 {
            return;
        }
        for dep in imports {
            if let Some(bom) = dep.version.as_deref().and_then(|v| (self.find)(&dep.group, &dep.artifact, v)) {
                Model::of_with(bom, self.find).collect_managed(out, depth + 1);
            }
        }
    }

    pub fn repositories(&self) -> Vec<(String, String)> {
        self.chain.iter().flat_map(|p| p.repositories.iter().map(|(id, url)| (id.clone(), self.resolve(url)))).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parents_properties_and_management() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir(root.join("app")).unwrap();
        std::fs::write(
            root.join("pom.xml"),
            r#"<project xmlns="http://maven.apache.org/POM/4.0.0">
                 <groupId>org.demo</groupId><artifactId>parent</artifactId><version>1.0</version>
                 <properties><junit.version>5.10.2</junit.version></properties>
                 <modules><module>app</module></modules>
                 <dependencyManagement><dependencies>
                   <dependency><groupId>org.junit.jupiter</groupId><artifactId>junit-jupiter</artifactId><version>${junit.version}</version></dependency>
                 </dependencies></dependencyManagement>
               </project>"#,
        )
        .unwrap();
        std::fs::write(
            root.join("app/pom.xml"),
            r#"<project><parent><groupId>org.demo</groupId><artifactId>parent</artifactId><version>1.0</version></parent>
                 <artifactId>app</artifactId>
                 <properties><guava.version>33.0.0-jre</guava.version></properties>
                 <dependencies>
                   <dependency><groupId>com.google.guava</groupId><artifactId>guava</artifactId><version>${guava.version}</version></dependency>
                   <dependency><groupId>org.junit.jupiter</groupId><artifactId>junit-jupiter</artifactId><scope>test</scope></dependency>
                 </dependencies></project>"#,
        )
        .unwrap();
        let model = Model::load(&root.join("app/pom.xml")).unwrap();
        assert_eq!(model.chain.len(), 2);
        assert_eq!(model.resolve("${guava.version}"), "33.0.0-jre");
        assert_eq!(model.resolve("${project.version}"), "1.0");
        let managed = model.managed();
        assert_eq!(managed[0].0.version.as_deref(), Some("5.10.2"));
        assert_eq!(managed[0].1, "org.demo:parent");
        assert_eq!(model.chain[1].modules, ["app"]);
    }
}
