//! Unit tests for the `mcp` module.

use super::*;
use crate::core::settings::MCP_PURPOSE_SEARCH;

fn server(name: &str, enabled: bool) -> McpServerConfig {
	McpServerConfig {
		name: name.into(),
		enabled,
		purpose: None,
		transport: McpTransport::Stdio {
			command: "mock".into(),
			args: Vec::new(),
			env: BTreeMap::new(),
		},
	}
}

#[test]
fn fingerprints_hash_configs_without_leaking_headers() {
	let server = server("remote", true);
	let baseline = fingerprint(&server);
	assert_eq!(baseline.len(), 16);
	assert_eq!(baseline, fingerprint(&server.clone()));
	let mut changed = server;
	changed.transport = McpTransport::Http {
		url: "https://example.test/mcp".into(),
		headers: BTreeMap::from([("Authorization".into(), "Bearer super-secret".into())]),
	};
	let changed_fingerprint = fingerprint(&changed);
	assert_ne!(baseline, changed_fingerprint);
	assert!(!changed_fingerprint.contains("secret"));
}

fn state(tools: Vec<McpTool>) -> McpServerState {
	McpServerState {
		connection: McpConnectionState::Connected,
		tools,
	}
}

fn tool(name: &str) -> McpTool {
	McpTool {
		name: name.into(),
		description: String::new(),
		schema: json!({ "type": "object" }),
	}
}

#[test]
fn exposes_connected_enabled_tools_with_namespaced_names() {
	let mut states = BTreeMap::new();
	states.insert(
		"my server".to_string(),
		state(vec![tool("read_file"), tool("read.file")]),
	);
	states.insert("offline".to_string(), {
		let mut value = state(vec![tool("echo")]);
		value.connection = McpConnectionState::Error("down".into());
		value
	});
	let servers = vec![
		server("my server", true),
		server("offline", true),
		server("disabled", false),
	];
	let specs = collect_tool_specs(&servers, &states);
	assert_eq!(specs.len(), 2);
	assert_eq!(specs[0].exposed_name, "mcp__my_server__read_file");
	assert_eq!(specs[0].server, "my server");
	assert_eq!(specs[0].tool, "read_file");
	assert!(specs[0].description.contains("my server"));
	assert_eq!(specs[1].exposed_name, "mcp__my_server__read_file_2");
}

#[test]
fn truncates_long_exposed_names_to_the_provider_limit() {
	let long_server = "s".repeat(80);
	let long_tool = "t".repeat(80);
	let mut states = BTreeMap::new();
	states.insert(long_server.clone(), state(vec![tool(&long_tool)]));
	let specs = collect_tool_specs(&[server(&long_server, true)], &states);
	assert_eq!(specs.len(), 1);
	assert_eq!(specs[0].exposed_name.chars().count(), MAX_TOOL_NAME_LEN);
	assert!(specs[0].exposed_name.starts_with("mcp__"));
}

#[test]
fn formats_text_error_and_structured_mcp_results() {
	let ok = CallToolResult::success(vec![
		ContentBlock::text("first"),
		ContentBlock::text("second"),
	]);
	assert_eq!(format_call_result(&ok), "first\nsecond");

	let error = CallToolResult::error(vec![ContentBlock::text("boom")]);
	assert_eq!(format_call_result(&error), "Error: boom");

	let structured = CallToolResult::structured(json!({ "value": 42 }));
	assert_eq!(format_call_result(&structured), "{\"value\":42}");

	let long = CallToolResult::success(vec![ContentBlock::text("x".repeat(30_000))]);
	let formatted = format_call_result(&long);
	assert!(formatted.chars().count() < 20_100);
	assert!(formatted.ends_with("(省略)"));
}

#[test]
fn mock_server_connects_and_echoes_without_spawning() {
	let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
	let manager = McpManager::new(tx, true);
	manager.sync_servers(&[server("mock", true)]);
	let event = rx.try_recv().expect("state event");
	let McpEvent::State {
		server: server_name,
		state,
	} = event;
	assert_eq!(server_name, "mock");
	assert_eq!(state.connection, McpConnectionState::Connected);
	assert_eq!(state.tools[0].name, "echo");
	assert_eq!(
		manager
			.call_tool("mock", "echo", json!({ "text": "hi" }))
			.unwrap(),
		"MCP echo from mock: hi"
	);

	// Disabling disconnects and reports Disconnected.
	manager.sync_servers(&[server("mock", false)]);
	let event = rx.try_recv().expect("disconnect event");
	let McpEvent::State { state, .. } = event;
	assert_eq!(state.connection, McpConnectionState::Disconnected);
}

#[test]
fn search_templates_fill_expected_endpoints_and_require_credentials() {
	assert_eq!(McpTemplate::ALL.len(), 7);
	assert_eq!(McpPurpose::Search.templates().len(), 4);
	assert_eq!(McpPurpose::BrowserUse.templates().len(), 3);
	assert_eq!(
		McpPurpose::Search.templates(),
		&[
			McpTemplate::Tavily,
			McpTemplate::Exa,
			McpTemplate::BraveSearch,
			McpTemplate::Perplexity,
		]
	);
	assert_eq!(
		McpPurpose::BrowserUse.templates(),
		&[
			McpTemplate::Playwright,
			McpTemplate::ChromeDevtools,
			McpTemplate::FirefoxMcp,
		]
	);
	for &template in McpTemplate::ALL {
		assert!(template.purpose().templates().contains(&template));
		assert_eq!(
			McpPurpose::from_key(template.purpose().key()),
			Some(template.purpose())
		);
	}
	assert_eq!(McpPurpose::Search.key(), "search");
	assert_eq!(McpPurpose::BrowserUse.key(), "browseruse");

	let tavily = McpTemplate::Tavily.transport();
	assert_eq!(
		tavily,
		McpTransport::Http {
			url: "https://mcp.tavily.com/mcp/".into(),
			headers: BTreeMap::from([("Authorization".to_string(), "Bearer ".to_string())]),
		}
	);
	assert!(validate_search_template_requirements(&tavily).is_err());
	let missing_token = McpTransport::Http {
		url: "https://mcp.tavily.com/mcp/".into(),
		headers: BTreeMap::from([("Authorization".to_string(), "Bearer ".to_string())]),
	};
	let error = validate_search_template_requirements(&missing_token).unwrap_err();
	assert!(error.contains("Bearer トークン必須"));
	let with_token = McpTransport::Http {
		url: "https://mcp.tavily.com/mcp".into(),
		headers: BTreeMap::from([(
			"authorization".to_string(),
			"bearer tvly-secret".to_string(),
		)]),
	};
	assert!(validate_search_template_requirements(&with_token).is_ok());

	let exa = McpTemplate::Exa.transport();
	assert_eq!(
		exa,
		McpTransport::Http {
			url: "https://mcp.exa.ai/mcp".into(),
			headers: BTreeMap::new(),
		}
	);
	assert!(validate_search_template_requirements(&exa).is_ok());
	assert!(
		validate_search_template_requirements(&McpTransport::Http {
			url: "https://example.test/mcp".into(),
			headers: BTreeMap::new(),
		})
		.is_ok()
	);

	let perplexity = McpTemplate::Perplexity.transport();
	assert_eq!(
		perplexity,
		McpTransport::Http {
			url: "https://api.perplexity.ai/mcp".into(),
			headers: BTreeMap::from([("Authorization".to_string(), "Bearer ".to_string())]),
		}
	);
	let error = validate_search_template_requirements(&perplexity).unwrap_err();
	assert!(error.contains("Perplexity は Bearer トークン必須"));
	let perplexity_with_token = McpTransport::Http {
		url: "https://api.perplexity.ai/mcp".into(),
		headers: BTreeMap::from([(
			"Authorization".to_string(),
			"Bearer pplx-secret".to_string(),
		)]),
	};
	assert!(validate_search_template_requirements(&perplexity_with_token).is_ok());
	let perplexity_custom_name = McpServerConfig {
		name: "pplx".into(),
		enabled: true,
		purpose: None,
		transport: perplexity,
	};
	assert!(McpTemplate::Perplexity.matches(&perplexity_custom_name));

	let brave = McpTemplate::BraveSearch.transport();
	assert_eq!(
		brave,
		McpTransport::Stdio {
			command: "npx".into(),
			args: vec![
				"-y".into(),
				"@brave/brave-search-mcp-server".into(),
				"--transport".into(),
				"stdio".into(),
			],
			env: BTreeMap::from([("BRAVE_API_KEY".to_string(), String::new())]),
		}
	);
	let error = validate_search_template_requirements(&brave).unwrap_err();
	assert!(error.contains("BRAVE_API_KEY"));
	// Registered templates are detected by name, endpoint or command
	// package (regardless of whether the server is enabled).
	let tavily_server = McpServerConfig {
		name: "My Tavily".into(),
		enabled: false,
		purpose: None,
		transport: McpTemplate::Tavily.transport(),
	};
	assert!(McpTemplate::Tavily.matches(&tavily_server));
	assert!(!McpTemplate::Exa.matches(&tavily_server));
	assert!(McpTemplate::Tavily.is_registered(&[tavily_server]));
	let exa_named = McpServerConfig {
		name: "exa".into(),
		enabled: true,
		purpose: None,
		transport: McpTransport::Http {
			url: "https://custom.example/mcp".into(),
			headers: BTreeMap::new(),
		},
	};
	assert!(McpTemplate::Exa.matches(&exa_named));
	let brave_server = McpServerConfig {
		name: "search".into(),
		enabled: true,
		purpose: None,
		transport: McpTemplate::BraveSearch.transport(),
	};
	assert!(McpTemplate::BraveSearch.matches(&brave_server));
	assert!(!McpTemplate::BraveSearch.matches(&McpServerConfig::stdio("x", "node", Vec::new())));
	assert!(!McpTemplate::ALL.iter().any(|template| {
		template.is_registered(&[McpServerConfig::http(
			"custom",
			"https://custom.example/mcp",
		)])
	}));

	let with_key = McpTransport::Stdio {
		command: "npx".into(),
		args: vec![
			"-y".into(),
			"@brave/brave-search-mcp-server".into(),
			"--transport".into(),
			"stdio".into(),
		],
		env: BTreeMap::from([("BRAVE_API_KEY".to_string(), "bsa-secret".to_string())]),
	};
	assert!(validate_search_template_requirements(&with_key).is_ok());

	// Search-category classification: the explicit `for: "search"` tag
	// stays search even after the config diverges from the template;
	// legacy configs without the tag still match by endpoint/package,
	// while ordinary custom servers stay in the general list.
	let tagged_custom = McpServerConfig {
		name: "custom-search".into(),
		enabled: true,
		purpose: Some(MCP_PURPOSE_SEARCH.into()),
		transport: McpTransport::Http {
			url: "https://custom.example/mcp".into(),
			headers: BTreeMap::new(),
		},
	};
	assert!(is_search_provider(&tagged_custom));
	let legacy_tavily = McpServerConfig {
		name: "legacy".into(),
		enabled: true,
		purpose: None,
		transport: McpTemplate::Tavily.transport(),
	};
	assert!(is_search_provider(&legacy_tavily));
	let ordinary = McpServerConfig::http("ordinary", "https://custom.example/mcp");
	assert!(!is_search_provider(&ordinary));
	let browseruse = McpServerConfig {
		name: "browser".into(),
		enabled: true,
		purpose: Some("browseruse".into()),
		transport: McpTransport::Http {
			url: "https://browser.example/mcp".into(),
			headers: BTreeMap::new(),
		},
	};
	assert!(!is_search_provider(&browseruse));
	assert!(is_browser_provider(&browseruse));
	assert_eq!(purpose_of(&browseruse), Some(McpPurpose::BrowserUse));
	assert_eq!(purpose_of(&tagged_custom), Some(McpPurpose::Search));
	assert_eq!(purpose_of(&ordinary), None);
	// Unknown `for` tags stay out of both template categories.
	let unknown = McpServerConfig {
		name: "unknown".into(),
		enabled: true,
		purpose: Some("other".into()),
		transport: McpTransport::Http {
			url: "https://other.example/mcp".into(),
			headers: BTreeMap::new(),
		},
	};
	assert_eq!(purpose_of(&unknown), None);
	assert!(!is_search_provider(&unknown));
	assert!(!is_browser_provider(&unknown));
}

#[test]
fn browser_templates_fill_stdio_commands_and_classify_servers() {
	let playwright = McpTemplate::Playwright.transport();
	assert_eq!(
		playwright,
		McpTransport::Stdio {
			command: "npx".into(),
			args: vec!["@playwright/mcp@latest".into(), "--headless".into()],
			env: BTreeMap::new(),
		}
	);
	assert!(validate_search_template_requirements(&playwright).is_ok());
	let chrome = McpTemplate::ChromeDevtools.transport();
	assert_eq!(
		chrome,
		McpTransport::Stdio {
			command: "npx".into(),
			args: vec![
				"-y".into(),
				"chrome-devtools-mcp@latest".into(),
				"--no-usage-statistics".into(),
			],
			env: BTreeMap::new(),
		}
	);
	assert!(validate_search_template_requirements(&chrome).is_ok());
	let firefox = McpTemplate::FirefoxMcp.transport();
	assert_eq!(
		firefox,
		McpTransport::Stdio {
			command: "npx".into(),
			args: vec![
				"-y".into(),
				"@mozilla/firefox-mcp@latest".into(),
				"--headless".into(),
				"--viewport".into(),
				"1280x720".into(),
			],
			env: BTreeMap::new(),
		}
	);
	assert!(validate_search_template_requirements(&firefox).is_ok());

	assert_eq!(McpTemplate::Playwright.name(), "Playwright");
	assert_eq!(McpTemplate::ChromeDevtools.name(), "Chrome Devtools");
	assert_eq!(McpTemplate::FirefoxMcp.name(), "Firefox MCP");
	assert_eq!(McpTemplate::Playwright.purpose(), McpPurpose::BrowserUse);
	assert_eq!(McpTemplate::Playwright.requirement(), "認証不要");

	// Template matching accepts version-pinned packages and ignores the
	// server name; the server is classified as browseruse either by its
	// `for` tag or by the legacy command.
	for template in [
		McpTemplate::Playwright,
		McpTemplate::ChromeDevtools,
		McpTemplate::FirefoxMcp,
	] {
		assert!(template.matches_transport(&template.transport()));
		assert!(template.matches(&McpServerConfig {
			name: "custom".into(),
			enabled: true,
			purpose: None,
			transport: template.transport(),
		}));
		let tagged = McpServerConfig {
			name: template.name().into(),
			enabled: true,
			purpose: Some("browseruse".into()),
			transport: McpTransport::Stdio {
				command: "node".into(),
				args: vec!["server.js".into()],
				env: BTreeMap::new(),
			},
		};
		assert!(template.is_registered(&[tagged]));
	}
	let legacy_playwright = McpServerConfig {
		name: "browser".into(),
		enabled: true,
		purpose: None,
		transport: McpTemplate::Playwright.transport(),
	};
	assert!(is_browser_provider(&legacy_playwright));
	assert!(!is_search_provider(&legacy_playwright));
	assert_eq!(purpose_of(&legacy_playwright), Some(McpPurpose::BrowserUse));
	assert!(!McpTemplate::Playwright.matches(&McpServerConfig::stdio("x", "node", Vec::new())));
	assert!(
		!McpTemplate::Playwright.is_registered(&[McpServerConfig::stdio(
			"browser",
			"npx",
			vec!["@playwright/test".into()],
		)])
	);
}

#[test]
fn parses_env_and_header_lines_from_the_add_form() {
	let env = parse_env_lines(" API_KEY = secret \n\n LOG_LEVEL=debug\nEMPTY=\n").unwrap();
	assert_eq!(
		env,
		BTreeMap::from([
			("API_KEY".to_string(), "secret".to_string()),
			("EMPTY".to_string(), String::new()),
			("LOG_LEVEL".to_string(), "debug".to_string()),
		])
	);
	assert!(
		parse_env_lines("NO_SEPARATOR")
			.unwrap_err()
			.contains("1 行目")
	);
	assert!(parse_env_lines("\n=value").unwrap_err().contains("2 行目"));

	let headers =
		parse_header_lines(" Authorization: Bearer token \nX-Trace: abc:def\n\nX-Empty:\n")
			.unwrap();
	assert_eq!(
		headers,
		BTreeMap::from([
			("Authorization".to_string(), "Bearer token".to_string()),
			("X-Empty".to_string(), String::new()),
			("X-Trace".to_string(), "abc:def".to_string()),
		])
	);
	assert!(
		parse_header_lines("MissingColon")
			.unwrap_err()
			.contains("1 行目")
	);
	assert!(
		parse_header_lines("\nBad Header: value")
			.unwrap_err()
			.contains("2 行目")
	);
	assert!(
		parse_header_lines("X-Test: bad\nvalue")
			.unwrap_err()
			.contains("2 行目")
	);

	let typed = typed_headers(&headers).unwrap();
	assert_eq!(
		typed
			.get(&HeaderName::from_static("authorization"))
			.unwrap(),
		&HeaderValue::from_static("Bearer token")
	);
	assert!(
		typed_headers(&BTreeMap::from([(
			"Bad Header".to_string(),
			"value".to_string()
		)]))
		.is_err()
	);
}

#[cfg(target_os = "windows")]
#[test]
fn spawns_stdio_children_through_the_windows_shell() {
	let env = BTreeMap::from([("HARNESS_MCP_TEST".to_string(), "1".to_string())]);
	runtime().block_on(async {
		let child = spawn_stdio_child("cmd.exe", &["/C".into(), "exit".into()], &env)
			.expect("stdio child through Windows shell");
		drop(child);
	});
}
