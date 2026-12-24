use super::*;

fn parse(functions: &str, undocumented: &str) -> ApiManifest {
    serde_json::from_str(&format!(
        r#"{{"version":"12.2.0.1","interface":120200,"enums":{{}},"constants":{{}},
            "events":{{}},"functions":{functions},"undocumentedFunctions":{undocumented}}}"#
    ))
    .unwrap()
}

#[test]
fn a_function_is_absent_only_if_the_client_was_observed() {
    let documented = r#"{"C_A.Get":{"args":[],"returns":[]}}"#;
    let unobserved = parse(documented, "[]");
    assert_eq!(unobserved.has_function("C_A.Get"), Some(true));
    assert_eq!(unobserved.has_function("C_A.Old"), None);

    let observed = parse(documented, r#"["strlen"]"#);
    assert_eq!(observed.has_function("strlen"), Some(true));
    assert_eq!(observed.has_function("C_A.Old"), Some(false));
}

#[test]
fn secure_hooks_are_allowed_unless_documented_otherwise() {
    let manifest = parse(
        r#"{"a":{"returns":[]},"b":{"returns":[],"SecureHooksAllowed":false}}"#,
        "[]",
    );
    assert!(manifest.functions["a"].secure_hooks_allowed);
    assert!(!manifest.functions["b"].secure_hooks_allowed);
}

#[test]
fn a_read_error_names_the_file() {
    let error = read(Path::new("/no/such/manifest.json")).unwrap_err();
    assert!(error.contains("/no/such/manifest.json"), "{error}");
}
