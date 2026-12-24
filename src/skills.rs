//! Agent Skills: discovers `SKILL.md` files under the user's
//! `~/.agents/skills` and the workspace's `.agents/skills`, builds the skill
//! catalog passed to the model, and reads skill files for the `read_skill`
//! tool. Nothing here depends on NSH.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

const SKILLS_DIR: &str = ".agents/skills";
const SKILL_FILE: &str = "SKILL.md";
const MAX_NAME_CHARS: usize = 64;
const MAX_DESCRIPTION_CHARS: usize = 1024;
/// Read-only skill files are truncated to this many characters.
pub const MAX_SKILL_FILE_CHARS: usize = 20_000;

/// Where a skill was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkillScope {
	/// `~/.agents/skills`
	User,
	/// `<workspace>/.agents/skills`
	Workspace,
}

/// One available skill from its `SKILL.md` frontmatter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skill {
	/// The skill's unique name (also its folder name).
	pub name: String,
	/// The one-line catalog description shown to the model.
	pub description: String,
	pub scope: SkillScope,
	/// Canonical path of the skill's `SKILL.md`.
	pub path: PathBuf,
	/// Canonical skill folder; `read_skill` only reads below it.
	pub dir: PathBuf,
}

/// The skills available for one workspace, sorted by name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SkillCatalog {
	skills: Vec<Skill>,
}

impl SkillCatalog {
	/// Discovers skills in `~/.agents/skills` (when `user_home` is given) and
	/// `<workspace_root>/.agents/skills` (when given, and staying inside the
	/// workspace). A workspace skill overrides a user skill with the same
	/// name.
	pub fn discover(user_home: Option<&Path>, workspace_root: Option<&Path>) -> Self {
		let mut skills: BTreeMap<String, Skill> = BTreeMap::new();
		if let Some(home) = user_home {
			for skill in scan_scope(&home.join(SKILLS_DIR), SkillScope::User) {
				skills.entry(skill.name.clone()).or_insert(skill);
			}
		}
		if let Some(root) = workspace_root {
			let skills_dir = root.join(SKILLS_DIR);
			// A workspace's `.agents/skills` must stay inside the workspace.
			let allowed = std::fs::canonicalize(root)
				.ok()
				.zip(std::fs::canonicalize(&skills_dir).ok())
				.is_some_and(|(root, skills)| skills.starts_with(&root));
			if allowed {
				for skill in scan_scope(&skills_dir, SkillScope::Workspace) {
					if skills
						.get(&skill.name)
						.is_some_and(|existing| existing.scope == SkillScope::Workspace)
					{
						continue;
					}
					skills.insert(skill.name.clone(), skill);
				}
			}
		}
		Self {
			skills: skills.into_values().collect(),
		}
	}

	/// The discovered skills, sorted by name.
	pub fn skills(&self) -> &[Skill] {
		&self.skills
	}

	/// A copy of this catalog without the skills whose names are listed in
	/// `disabled` (used by the skills settings tab and `read_skill`).
	pub fn without(&self, disabled: &[String]) -> Self {
		Self {
			skills: self
				.skills
				.iter()
				.filter(|skill| !disabled.iter().any(|name| name == &skill.name))
				.cloned()
				.collect(),
		}
	}

	pub fn is_empty(&self) -> bool {
		self.skills.is_empty()
	}

	/// The `# Skills` prompt section sent to the model, or `None` when no
	/// skills are available.
	pub fn prompt_section(&self) -> Option<String> {
		if self.is_empty() {
			return None;
		}
		let mut out = String::from(
			"# Skills\n\n\
Skills provide specialized instructions and workflows for specific tasks. \
When a task matches a skill's description, call the `read_skill` tool with the skill's name \
(and a relative `path` for bundled files) before acting on it.\n\n\
<available_skills>\n",
		);
		for skill in self.skills() {
			out.push_str("<skill>\n");
			out.push_str(&format!("<name>{}</name>\n", skill.name));
			out.push_str(&format!(
				"<description>{}</description>\n",
				skill.description
			));
			out.push_str(&format!(
				"<location>{}</location>\n",
				display_path(&skill.path)
			));
			out.push_str("</skill>\n");
		}
		out.push_str("</available_skills>");
		Some(out)
	}

	/// Reads a skill's `SKILL.md` (or a file inside its folder when `relative`
	/// is given), refusing paths that leave the skill folder.
	pub fn read(&self, name: &str, relative: Option<&str>) -> Result<String, String> {
		let skill = self.skill(name)?;
		let relative = relative
			.map(str::trim)
			.filter(|path| !path.is_empty())
			.unwrap_or(SKILL_FILE);
		read_path(&skill.dir, relative)
	}

	/// The body of a skill's `SKILL.md` without its frontmatter (`---` block),
	/// truncated to [`MAX_SKILL_FILE_CHARS`]. Used when a message attaches a
	/// skill with an `@skill-name` mention.
	pub fn doc_body(&self, name: &str) -> Result<String, String> {
		let text = self.read(name, None)?;
		Ok(strip_frontmatter(&text).trim().to_string())
	}

	fn skill(&self, name: &str) -> Result<&Skill, String> {
		self.skills
			.iter()
			.find(|skill| skill.name == name)
			.ok_or_else(|| {
				format!("スキルが見つかりません: {name}（カタログにある名前を指定してください）")
			})
	}
}

/// Reads `relative` inside the skill folder `dir`, refusing paths that leave
/// the folder or name no file.
fn read_path(dir: &Path, relative: &str) -> Result<String, String> {
	let path = Path::new(relative);
	let mut clean = PathBuf::new();
	for component in path.components() {
		match component {
			Component::Normal(part) => clean.push(part),
			Component::CurDir => {}
			Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
				return Err(format!("スキルの外は参照できません: {relative}"));
			}
		}
	}
	if clean.as_os_str().is_empty() {
		return Err(format!("パスが不正です: {relative}"));
	}
	let target = dir.join(&clean);
	let canonical = std::fs::canonicalize(&target)
		.map_err(|error| format!("スキルのファイルを開けません ({relative}): {error}"))?;
	if !canonical.starts_with(dir) {
		return Err(format!("スキルの外は参照できません: {relative}"));
	}
	if !canonical.is_file() {
		return Err(format!("スキルのファイルではありません: {relative}"));
	}
	let bytes = crate::storage::read_bytes_limited(&canonical, crate::storage::MAX_READ_BYTES)
		.map_err(|error| format!("スキルのファイルを読めません ({relative}): {error}"))?;
	let content = String::from_utf8_lossy(&bytes);
	Ok(truncate_chars(&content, MAX_SKILL_FILE_CHARS))
}

/// Removes the leading YAML frontmatter block (`---` ... `---`) when present.
fn strip_frontmatter(text: &str) -> &str {
	let text = text.strip_prefix('\u{feff}').unwrap_or(text);
	let mut offset = 0usize;
	let mut lines = text.split_inclusive('\n');
	let Some(first) = lines.next() else {
		return text;
	};
	if !is_fence(first.trim_end()) {
		return text;
	}
	offset += first.len();
	for line in lines {
		offset += line.len();
		if is_fence(line.trim_end()) {
			return text.get(offset..).unwrap_or("");
		}
	}
	text
}

fn scan_scope(root: &Path, scope: SkillScope) -> Vec<Skill> {
	let Ok(canonical_root) = std::fs::canonicalize(root) else {
		return Vec::new();
	};
	if !canonical_root.is_dir() {
		return Vec::new();
	}
	let Ok(entries) = std::fs::read_dir(&canonical_root) else {
		return Vec::new();
	};
	let mut dirs: Vec<PathBuf> = entries
		.filter_map(|entry| entry.ok().map(|entry| entry.path()))
		.collect();
	dirs.sort();
	let mut found = Vec::new();
	for dir in dirs {
		let Some(folder_name) = dir.file_name().and_then(|name| name.to_str()) else {
			continue;
		};
		if !dir.is_dir() {
			continue;
		}
		let Ok(skill_dir) = std::fs::canonicalize(&dir) else {
			continue;
		};
		// A symlinked skill folder must stay inside the skills root.
		if !skill_dir.starts_with(&canonical_root) {
			continue;
		}
		let Ok(skill_path) = std::fs::canonicalize(skill_dir.join(SKILL_FILE)) else {
			continue;
		};
		if !skill_path.starts_with(&skill_dir) || !skill_path.is_file() {
			continue;
		}
		let Ok(bytes) =
			crate::storage::read_bytes_limited(&skill_path, crate::storage::MAX_READ_BYTES)
		else {
			continue;
		};
		let Ok(text) = String::from_utf8(bytes) else {
			continue;
		};
		let Some(metadata) = parse_metadata(&text) else {
			continue;
		};
		if metadata.name != folder_name || !valid_name(&metadata.name) {
			continue;
		}
		let description = normalize_description(&metadata.description);
		if description.is_empty() {
			continue;
		}
		found.push(Skill {
			name: metadata.name,
			description,
			scope,
			path: skill_path,
			dir: skill_dir,
		});
	}
	found
}

fn valid_name(name: &str) -> bool {
	let chars = name.chars().count();
	(1..=MAX_NAME_CHARS).contains(&chars)
		&& !name.starts_with('-')
		&& !name.ends_with('-')
		&& !name.contains("--")
		&& name
			.chars()
			.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

fn normalize_description(text: &str) -> String {
	let description: String = text
		.split_whitespace()
		.collect::<Vec<_>>()
		.join(" ")
		.chars()
		.take(MAX_DESCRIPTION_CHARS)
		.collect();
	description.trim().to_string()
}

fn display_path(path: &Path) -> String {
	let text = path.to_string_lossy().into_owned();
	text.strip_prefix(r"\\?\")
		.unwrap_or(&text)
		.replace('\\', "/")
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
	if text.chars().count() <= max_chars {
		return text.to_string();
	}
	let mut out: String = text.chars().take(max_chars).collect();
	out.push_str("\n…(省略)");
	out
}

struct Metadata {
	name: String,
	description: String,
}

fn parse_metadata(text: &str) -> Option<Metadata> {
	let text = text.strip_prefix('\u{feff}').unwrap_or(text);
	let mut lines = text.lines();
	let first = lines.next()?;
	if !is_fence(first) {
		return None;
	}
	let mut yaml: Vec<&str> = Vec::new();
	let mut closed = false;
	for line in lines.by_ref() {
		if is_fence(line) {
			closed = true;
			break;
		}
		yaml.push(line);
	}
	if !closed {
		return None;
	}
	let fields = parse_fields(&yaml);
	let name = fields.get("name")?.trim().to_string();
	let description = fields.get("description")?.trim().to_string();
	if name.is_empty() || description.is_empty() {
		return None;
	}
	Some(Metadata { name, description })
}

fn is_fence(line: &str) -> bool {
	matches!(line.trim(), "---" | "...")
}

fn parse_fields(lines: &[&str]) -> BTreeMap<String, String> {
	let mut fields = BTreeMap::new();
	let mut i = 0;
	while i < lines.len() {
		let line = lines[i];
		let trimmed = line.trim();
		if trimmed.is_empty() || trimmed.starts_with('#') || starts_indented(line) {
			i += 1;
			continue;
		}
		let Some((key, raw_value)) = line.split_once(':') else {
			i += 1;
			continue;
		};
		let key = key.trim();
		if key.is_empty() || key.contains(char::is_whitespace) {
			i += 1;
			continue;
		}
		let value = raw_value.trim();
		i += 1;
		if let Some(folded) = block_scalar_kind(value) {
			let mut block = Vec::new();
			while i < lines.len() {
				let next = lines[i];
				if next.trim().is_empty() || starts_indented(next) {
					block.push(next);
					i += 1;
				} else {
					break;
				}
			}
			fields.insert(key.to_string(), parse_block(&block, folded));
			continue;
		}
		let mut text = value.to_string();
		let mut continuation = Vec::new();
		while i < lines.len() {
			let next = lines[i];
			if next.trim().is_empty() || starts_indented(next) {
				if !next.trim().is_empty() {
					continuation.push(next.trim());
				}
				i += 1;
			} else {
				break;
			}
		}
		if value.is_empty() {
			fields.insert(key.to_string(), continuation.join(" "));
		} else {
			if !continuation.is_empty() && !is_quoted(value) {
				text.push(' ');
				text.push_str(&continuation.join(" "));
			}
			fields.insert(key.to_string(), unquote_scalar(&text));
		}
	}
	fields
}

fn starts_indented(line: &str) -> bool {
	line.starts_with([' ', '\t'])
}

fn block_scalar_kind(value: &str) -> Option<bool> {
	let mut chars = value.chars();
	let marker = chars.next()?;
	if marker != '>' && marker != '|' {
		return None;
	}
	let rest = chars.as_str();
	let valid = rest
		.chars()
		.all(|c| c == '-' || c == '+' || c.is_ascii_digit());
	if valid { Some(marker == '>') } else { None }
}

fn parse_block(lines: &[&str], folded: bool) -> String {
	let indent = lines
		.iter()
		.filter(|line| !line.trim().is_empty())
		.map(|line| line.chars().take_while(|c| *c == ' ' || *c == '\t').count())
		.min()
		.unwrap_or(0);
	let stripped: Vec<String> = lines
		.iter()
		.map(|line| {
			if line.trim().is_empty() {
				String::new()
			} else {
				line.chars().skip(indent).collect()
			}
		})
		.collect();
	if !folded {
		return stripped.join("\n").trim().to_string();
	}
	let mut out = String::new();
	let mut first = true;
	let mut blanks = 0;
	for line in &stripped {
		if line.trim().is_empty() {
			blanks += 1;
			continue;
		}
		if !first {
			if blanks > 0 {
				for _ in 0..blanks {
					out.push('\n');
				}
			} else {
				out.push(' ');
			}
		}
		out.push_str(line.trim());
		first = false;
		blanks = 0;
	}
	out
}

fn is_quoted(value: &str) -> bool {
	let value = value.trim();
	value.len() >= 2
		&& ((value.starts_with('"') && value.ends_with('"'))
			|| (value.starts_with('\'') && value.ends_with('\'')))
}

fn unquote_scalar(raw: &str) -> String {
	let trimmed = raw.trim();
	if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
		serde_json::from_str::<String>(trimmed).unwrap_or_else(|_| {
			trimmed[1..trimmed.len() - 1]
				.replace("\\n", "\n")
				.replace("\\\"", "\"")
		})
	} else if trimmed.len() >= 2 && trimmed.starts_with('\'') && trimmed.ends_with('\'') {
		trimmed[1..trimmed.len() - 1].replace("''", "'")
	} else {
		trimmed.to_string()
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn temp_base(name: &str) -> PathBuf {
		std::env::temp_dir().join(format!(
			"harness-skills-{name}-{}-{}",
			std::process::id(),
			std::time::SystemTime::now()
				.duration_since(std::time::UNIX_EPOCH)
				.unwrap()
				.as_nanos()
		))
	}

	fn write_skill(base: &Path, folder: &str, content: &str) {
		let dir = base.join(SKILLS_DIR).join(folder);
		std::fs::create_dir_all(&dir).unwrap();
		std::fs::write(dir.join(SKILL_FILE), content).unwrap();
	}

	#[test]
	fn discovers_user_and_workspace_skills_and_builds_a_catalog() {
		let base = temp_base("discover");
		let home = base.join("home");
		let workspace = base.join("workspace");
		write_skill(
			&home,
			"user-skill",
			"---\nname: user-skill\ndescription: >-\n  A user skill\n  with a folded description.\n---\n\n# User skill\n",
		);
		write_skill(
			&workspace,
			"work-skill",
			"---\nname: work-skill\ndescription: \"A workspace skill\"\n---\n\n# Work skill\n",
		);
		// Files and folders without a valid SKILL.md are ignored.
		std::fs::create_dir_all(workspace.join(SKILLS_DIR).join("empty")).unwrap();
		std::fs::write(workspace.join(SKILLS_DIR).join("not-a-skill"), "x").unwrap();
		// Bundled files are readable relative to the skill folder.
		let reference_dir = workspace.join(SKILLS_DIR).join("work-skill/references");
		std::fs::create_dir_all(&reference_dir).unwrap();
		std::fs::write(reference_dir.join("guide.md"), "Bundled guide\n").unwrap();
		std::fs::write(workspace.join("outside.txt"), "secret\n").unwrap();

		let catalog = SkillCatalog::discover(Some(&home), Some(&workspace));
		let names: Vec<&str> = catalog
			.skills()
			.iter()
			.map(|skill| skill.name.as_str())
			.collect();
		assert_eq!(names, vec!["user-skill", "work-skill"]);
		assert_eq!(catalog.skills()[0].scope, SkillScope::User);
		assert_eq!(catalog.skills()[1].scope, SkillScope::Workspace);
		assert_eq!(
			catalog.skills()[0].description,
			"A user skill with a folded description."
		);

		let prompt = catalog.prompt_section().unwrap();
		assert!(prompt.starts_with("# Skills\n"), "{prompt}");
		assert!(prompt.contains("<available_skills>"), "{prompt}");
		assert!(prompt.contains("<name>user-skill</name>"), "{prompt}");
		assert!(
			prompt.contains("<description>A user skill with a folded description.</description>"),
			"{prompt}"
		);
		assert!(
			prompt.contains(".agents/skills/work-skill/SKILL.md"),
			"{prompt}"
		);

		let body = catalog.read("work-skill", None).unwrap();
		assert!(body.contains("# Work skill"), "{body}");
		assert_eq!(
			catalog
				.read("work-skill", Some("references/guide.md"))
				.unwrap(),
			"Bundled guide\n"
		);
		assert!(catalog.read("work-skill", Some("../outside.txt")).is_err());
		assert!(catalog.read("work-skill", Some("/outside.txt")).is_err());
		assert!(catalog.read("work-skill", Some("missing.md")).is_err());
		assert!(catalog.read("missing", None).is_err());

		assert!(
			SkillCatalog::discover(Some(&home), None)
				.prompt_section()
				.is_some()
		);
		assert!(
			SkillCatalog::discover(None, Some(&workspace))
				.prompt_section()
				.is_some()
		);
		let _ = std::fs::remove_dir_all(&base);
	}

	#[test]
	fn filters_out_disabled_skills() {
		let base = temp_base("disabled");
		let workspace = base.join("workspace");
		write_skill(
			&workspace,
			"keep-skill",
			"---\nname: keep-skill\ndescription: Keep this skill\n---\n\nKeep body\n",
		);
		write_skill(
			&workspace,
			"hide-skill",
			"---\nname: hide-skill\ndescription: Hide this skill\n---\n\nHide body\n",
		);
		let catalog = SkillCatalog::discover(None, Some(&workspace));
		let filtered = catalog.without(&["hide-skill".to_string()]);
		let names: Vec<&str> = filtered
			.skills()
			.iter()
			.map(|skill| skill.name.as_str())
			.collect();
		assert_eq!(names, vec!["keep-skill"]);
		let prompt = filtered.prompt_section().unwrap();
		assert!(prompt.contains("keep-skill"), "{prompt}");
		assert!(!prompt.contains("hide-skill"), "{prompt}");
		assert!(filtered.read("keep-skill", None).is_ok());
		assert!(filtered.read("hide-skill", None).is_err());
		let _ = std::fs::remove_dir_all(&base);
	}

	#[test]
	fn workspace_skill_overrides_a_user_skill_of_the_same_name() {
		let base = temp_base("override");
		let home = base.join("home");
		let workspace = base.join("workspace");
		write_skill(
			&home,
			"shared",
			"---\nname: shared\ndescription: User version\n---\n\nUser body\n",
		);
		write_skill(
			&workspace,
			"shared",
			"---\nname: shared\ndescription: Workspace version\n---\n\nWorkspace body\n",
		);

		let catalog = SkillCatalog::discover(Some(&home), Some(&workspace));
		assert_eq!(catalog.skills().len(), 1);
		assert_eq!(catalog.skills()[0].scope, SkillScope::Workspace);
		assert_eq!(catalog.skills()[0].description, "Workspace version");
		assert!(
			catalog
				.read("shared", None)
				.unwrap()
				.contains("Workspace body")
		);
		let _ = std::fs::remove_dir_all(&base);
	}

	#[test]
	fn skips_skills_with_invalid_frontmatter_or_names() {
		let base = temp_base("invalid");
		let workspace = base.join("workspace");
		write_skill(&workspace, "no-frontmatter", "# Just a file\n");
		write_skill(
			&workspace,
			"missing-description",
			"---\nname: missing-description\n---\n\nbody\n",
		);
		write_skill(
			&workspace,
			"wrong-name",
			"---\nname: other-name\ndescription: Mismatch\n---\n",
		);
		write_skill(
			&workspace,
			"Bad_Name",
			"---\nname: Bad_Name\ndescription: Invalid name\n---\n",
		);
		write_skill(
			&workspace,
			"valid",
			"---\nname: valid\ndescription: Valid skill\n---\n",
		);

		let catalog = SkillCatalog::discover(None, Some(&workspace));
		let names: Vec<&str> = catalog
			.skills()
			.iter()
			.map(|skill| skill.name.as_str())
			.collect();
		assert_eq!(names, vec!["valid"]);
		let _ = std::fs::remove_dir_all(&base);
	}

	#[test]
	fn parses_common_yaml_frontmatter_shapes() {
		let metadata = parse_metadata(
			"---\nname: block-skill\ndescription: |\n  First line\n  Second line\nlicense: MIT\n---\nbody\n",
		)
		.unwrap();
		assert_eq!(metadata.name, "block-skill");
		assert_eq!(metadata.description, "First line\nSecond line");

		let metadata = parse_metadata(
			"---\nname: quoted-skill\ndescription: 'It''s quoted'\nmetadata:\n  author: test\n---\nbody\n",
		)
		.unwrap();
		assert_eq!(metadata.description, "It's quoted");
		assert_eq!(
			normalize_description("  A\n  long\n\n description  "),
			"A long description"
		);
	}

	#[test]
	fn empty_catalog_has_no_prompt_section() {
		let catalog = SkillCatalog::discover(None, None);
		assert!(catalog.is_empty());
		assert_eq!(catalog.prompt_section(), None);
		assert!(catalog.read("anything", None).is_err());
	}

	#[test]
	fn doc_body_strips_the_frontmatter_and_keeps_the_body() {
		let base = temp_base("doc-body");
		let workspace = base.join("workspace");
		write_skill(
			&workspace,
			"body-skill",
			"---\nname: body-skill\ndescription: Body skill\n---\n\n# Body\n\nInstructions.\n",
		);
		write_skill(&workspace, "plain", "---\nname: plain\ndescription: Plain skill\n---\n# No frontmatter\n");
		let catalog = SkillCatalog::discover(None, Some(&workspace));
		assert_eq!(
			catalog.doc_body("body-skill").unwrap(),
			"# Body\n\nInstructions."
		);
		assert_eq!(catalog.doc_body("plain").unwrap(), "# No frontmatter");
		assert!(catalog.doc_body("missing").is_err());
		let _ = std::fs::remove_dir_all(&base);
	}
}
