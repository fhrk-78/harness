//! Unit tests for the `skills` module.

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
	write_skill(
		&workspace,
		"plain",
		"---\nname: plain\ndescription: Plain skill\n---\n# No frontmatter\n",
	);
	let catalog = SkillCatalog::discover(None, Some(&workspace));
	assert_eq!(
		catalog.doc_body("body-skill").unwrap(),
		"# Body\n\nInstructions."
	);
	assert_eq!(catalog.doc_body("plain").unwrap(), "# No frontmatter");
	assert!(catalog.doc_body("missing").is_err());
	let _ = std::fs::remove_dir_all(&base);
}
