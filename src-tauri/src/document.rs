use base64::prelude::{Engine, BASE64_STANDARD};
use image::{ImageReader, Limits};
use percent_encoding::percent_decode_str;
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{self, Cursor, Read},
    path::{Component, Path, PathBuf},
};
use url::Url;

pub const MARKDOWN_LIMIT: u64 = 20 * 1024 * 1024;
pub const ASSET_LIMIT: u64 = 100 * 1024 * 1024;

#[derive(Default, Deserialize)]
struct Frontmatter {
    title: Option<String>,
    author: Option<String>,
    source_url: Option<String>,
    source_id: Option<SourceId>,
    source_type: Option<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum SourceId {
    Text(String),
    Number(u64),
}

pub struct Document {
    pub title: String,
    pub author: Option<String>,
    pub source_url: Option<String>,
    pub source_key: Option<String>,
    pub hash: String,
    pub body: String,
    pub words: usize,
    pub references: Vec<(String, bool)>,
    pub too_many_references: bool,
}

pub fn is_markdown(path: &Path) -> bool {
    path.extension()
        .and_then(|value| value.to_str())
        .is_some_and(|extension| {
            extension.eq_ignore_ascii_case("md") || extension.eq_ignore_ascii_case("markdown")
        })
}

pub fn read_source(path: &Path) -> io::Result<String> {
    let mut bytes = Vec::new();
    File::open(path)?
        .take(MARKDOWN_LIMIT + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MARKDOWN_LIMIT {
        return Err(io::Error::other("Markdown file exceeds 20 MiB."));
    }
    String::from_utf8(bytes).map_err(|_| io::Error::other("Markdown must be UTF-8."))
}

pub fn read_document(path: &Path) -> io::Result<Document> {
    let text = read_source(path)?;
    Ok(parse(
        path,
        text.trim_start_matches('\u{feff}'),
        text.as_bytes(),
    ))
}

pub fn reader_markdown(text: &str) -> &str {
    frontmatter(text.trim_start_matches('\u{feff}')).1
}

fn parse(path: &Path, text: &str, original: &[u8]) -> Document {
    let (front, markdown) = frontmatter(text);
    let mut heading = String::new();
    let mut collecting_heading = false;
    let mut saw_heading = false;
    let mut body = String::new();
    let mut references = Vec::new();
    let mut too_many_references = false;
    for event in Parser::new_ext(
        markdown,
        Options::ENABLE_GFM
            | Options::ENABLE_TABLES
            | Options::ENABLE_TASKLISTS
            | Options::ENABLE_STRIKETHROUGH,
    ) {
        match event {
            Event::Start(Tag::Heading { .. }) if !saw_heading => collecting_heading = true,
            Event::End(TagEnd::Heading(_)) => {
                saw_heading = true;
                collecting_heading = false;
            }
            Event::Start(tag @ (Tag::Image { .. } | Tag::Link { .. })) => {
                if references.len() >= 10_000 {
                    too_many_references = true;
                    continue;
                }
                match tag {
                    Tag::Image { dest_url, .. } => references.push((dest_url.into_string(), true)),
                    Tag::Link { dest_url, .. } => references.push((dest_url.into_string(), false)),
                    _ => unreachable!(),
                }
            }
            Event::Text(text) | Event::Code(text) => {
                if collecting_heading {
                    heading.push_str(&text);
                }
                if !body.ends_with(char::is_whitespace) && !body.is_empty() {
                    body.push(' ');
                }
                body.push_str(&text);
            }
            Event::SoftBreak | Event::HardBreak => {
                if collecting_heading {
                    heading.push(' ');
                }
                body.push(' ');
            }
            _ => {}
        }
    }
    let header = || {
        markdown
            .lines()
            .take(16)
            .filter_map(|line| line.split_once(':'))
    };
    let field = |key: &str| {
        header()
            .find(|(label, _)| label.trim().eq_ignore_ascii_case(key))
            .and_then(|(_, value)| nonempty(value.replace("\\_", "_").replace("\\*", "*")))
    };
    let title = front
        .title
        .and_then(nonempty)
        .or_else(|| nonempty(heading))
        .unwrap_or_else(|| {
            path.file_stem()
                .unwrap_or(path.as_os_str())
                .to_string_lossy()
                .into_owned()
        });
    let author = front.author.and_then(nonempty).or_else(|| field("Author"));
    let source_url = front
        .source_url
        .and_then(http_url)
        .or_else(|| field("Source").and_then(http_url));
    let source_key = source_url.as_deref().and_then(x_key).or_else(|| {
        if front.source_type.as_deref() != Some("x") {
            return None;
        }
        let id = match front.source_id? {
            SourceId::Text(value) => value,
            SourceId::Number(value) => value.to_string(),
        };
        numeric_key(&id)
    });
    Document {
        title,
        author,
        source_url,
        source_key,
        hash: BASE64_STANDARD.encode(Sha256::digest(original)),
        words: body.split_whitespace().count(),
        body,
        references,
        too_many_references,
    }
}

fn frontmatter(text: &str) -> (Frontmatter, &str) {
    let mut lines = text.split_inclusive('\n');
    let Some(first) = lines.next().filter(|line| line.trim_end() == "---") else {
        return (Frontmatter::default(), text);
    };
    let start = first.len();
    let mut offset = start;
    for line in lines {
        if offset - start > 32 * 1024 {
            break;
        }
        if line.trim_end() == "---" {
            let header = &text[start..offset];
            if let Ok(value) = serde_yaml_ng::from_str::<Frontmatter>(header) {
                return (value, &text[offset + line.len()..]);
            }
            if header.lines().any(|line| {
                line.split_once(':').is_some_and(|(key, _)| {
                    matches!(
                        key.trim(),
                        "title"
                            | "author"
                            | "source_url"
                            | "source_type"
                            | "source_id"
                            | "format_version"
                            | "tags"
                            | "series"
                            | "series_part"
                    )
                })
            }) {
                return (Frontmatter::default(), &text[offset + line.len()..]);
            }
            break;
        }
        offset += line.len();
    }
    (Frontmatter::default(), text)
}

fn nonempty(value: String) -> Option<String> {
    let value: String = value.trim().chars().take(512).collect();
    (!value.is_empty()).then_some(value)
}

fn http_url(value: String) -> Option<String> {
    let url = Url::parse(value.trim()).ok()?;
    matches!(url.scheme(), "http" | "https").then(|| url.to_string())
}

fn x_key(value: &str) -> Option<String> {
    let url = Url::parse(value).ok()?;
    if !matches!(
        url.host_str()?,
        "x.com" | "www.x.com" | "twitter.com" | "www.twitter.com"
    ) {
        return None;
    }
    let mut parts = url.path().trim_end_matches('/').split('/').skip(1);
    let user = parts.next()?;
    let route = parts.next()?;
    let id = parts.next()?;
    if user.is_empty() || !matches!(route, "status" | "article") || parts.next().is_some() {
        return None;
    }
    numeric_key(id)
}

fn numeric_key(value: &str) -> Option<String> {
    (!value.is_empty() && value.len() <= 24 && value.bytes().all(|byte| byte.is_ascii_digit()))
        .then(|| format!("x:{}", value))
}

// Resolve against a document path already relative to its authorized root.
pub fn local_reference(document: &Path, reference: &str) -> Option<PathBuf> {
    if reference.len() > 4096 {
        return None;
    }
    let encoded = reference.split(['?', '#']).next()?;
    let decoded = percent_decode_str(encoded).decode_utf8().ok()?;
    if decoded.is_empty()
        || decoded.starts_with('/')
        || decoded.contains(['\\', ':'])
        || decoded.chars().any(char::is_control)
    {
        return None;
    }
    let mut path = document.parent()?.to_path_buf();
    for component in Path::new(decoded.as_ref()).components() {
        match component {
            Component::Normal(name) if !name.to_string_lossy().starts_with('.') => path.push(name),
            Component::CurDir => {}
            Component::ParentDir if path.pop() => {}
            _ => return None,
        }
    }
    (!path.as_os_str().is_empty()).then_some(path)
}

pub fn safe_file(root: &Path, relative: &Path) -> Option<PathBuf> {
    let mut candidate = root.to_path_buf();
    for component in relative.components() {
        let Component::Normal(name) = component else {
            return None;
        };
        candidate.push(name);
        if fs::symlink_metadata(&candidate).ok()?.is_symlink() {
            return None;
        }
    }
    if !candidate.metadata().ok()?.is_file() {
        return None;
    }
    let canonical = candidate.canonicalize().ok()?;
    canonical.starts_with(root).then_some(canonical)
}

pub fn cover_candidates(path: &Path, document: &Document) -> String {
    let mut seen = std::collections::HashSet::new();
    document
        .references
        .iter()
        .filter(|(_, image)| *image)
        .filter_map(|(reference, _)| local_reference(path, reference))
        .filter_map(|path| path.into_os_string().into_string().ok())
        .filter(|path| seen.insert(path.clone()))
        .take(128)
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn cover(root: &Path, candidates: &str) -> (Option<PathBuf>, Option<String>) {
    let image = candidates.lines().find_map(|candidate| {
        let relative = Path::new(candidate);
        let file = safe_file(root, relative)?;
        thumbnail(&file).map(|thumbnail| (relative.to_path_buf(), thumbnail))
    });
    match image {
        Some((path, thumbnail)) => (Some(path), Some(thumbnail)),
        None => (None, None),
    }
}

fn thumbnail(file: &Path) -> Option<String> {
    const DECODE_INPUT_LIMIT: u64 = 24 * 1024 * 1024;
    let mut bytes = Vec::new();
    File::open(file)
        .ok()?
        .take(DECODE_INPUT_LIMIT + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > DECODE_INPUT_LIMIT {
        return None;
    }
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    let image = reader.decode().ok()?.thumbnail(96, 96).to_rgb8();
    let mut data = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut data, 76)
        .encode_image(&image)
        .ok()?;
    Some(format!(
        "data:image/jpeg;base64,{}",
        BASE64_STANDARD.encode(data)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_frontmatter_and_falls_back_for_invalid_frontmatter() {
        let path = Path::new("article.md");
        let valid = "---\ntitle: Frontmatter title\nsource_type: x\nsource_id: '2120000000000000001'\n---\n# Heading\n\nBody";
        let article = parse(path, valid, valid.as_bytes());
        assert_eq!(article.title, "Frontmatter title");
        assert_eq!(article.source_key.as_deref(), Some("x:2120000000000000001"));
        let invalid = "---\ntitle: [\n---\n\n# First heading\n\nAuthor: @sample\\_author";
        let article = parse(path, invalid, invalid.as_bytes());
        assert_eq!(article.title, "First heading");
        assert_eq!(article.author.as_deref(), Some("@sample_author"));
    }
}
