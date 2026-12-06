use super::*;

#[test]
fn decodes_report_options_from_the_api_shape() {
    let options: ReportOptions = serde_json::from_value(json!({
        "launchers": [{"value": "steam", "label": "Steam"}],
        "runners": [{"name": "GE-Proton", "versions": ["10-10"], "recommended": true}],
        "survey": {
            "starts": {"yes": "Yes", "no": "No"},
            "tweaks": {"none": "None", "needed": "Needed"},
            "impact": {"none": "None", "minor": "Minor"},
            "performance": {"smooth": "Smooth", "poor": "Poor"},
            "issues": {"crashes": "Crashes"}
        },
        "system": {
            "cpuVendors": {"unknown": "Unknown", "intel": "Intel"},
            "gpuVendors": {"unknown": "Unknown", "amd": "AMD"},
            "architectures": {"x86_64": "x86_64"},
            "displayServers": {"wayland": "Wayland"}
        }
    }))
    .unwrap();

    assert_eq!(options.runners[0].versions, ["10-10"]);
    assert_eq!(
        values_as_options(&options.system.cpu_vendors)["Intel"],
        "Intel"
    );
    assert_eq!(options.survey.issues["crashes"], "Crashes");
}

#[test]
fn rating_suggestion_matches_web_questionnaire_rules() {
    let mut draft = Draft {
        starts: "yes".into(),
        tweaks: "none".into(),
        impact: "none".into(),
        performance: "smooth".into(),
        ..Draft::default()
    };
    assert_eq!(suggested_rating(&draft), "platinum");
    draft.impact = "significant".into();
    assert_eq!(suggested_rating(&draft), "silver");
    draft.impact = "none".into();
    draft.performance = "poor".into();
    assert_eq!(suggested_rating(&draft), "silver");
    draft.starts = "no".into();
    assert_eq!(suggested_rating(&draft), "broken");
}

#[test]
fn native_report_omits_runner_and_unset_optional_fields() {
    let draft = Draft {
        launcher: "native".into(),
        starts: "no".into(),
        rating: "broken".into(),
        ..Draft::default()
    };
    let body = report_body(
        &draft,
        ReportSystem {
            distro: "Linux".into(),
            kernel: String::new(),
            cpu: String::new(),
            cpu_vendor: String::new(),
            gpu_model: String::new(),
            gpu_vendor: String::new(),
            driver_version: String::new(),
            desktop: String::new(),
            architecture: String::new(),
            display_server: String::new(),
            ram_gb: String::new(),
        },
        true,
        "ignored".into(),
        "ignored".into(),
    );
    assert_eq!(body["runnerName"], "");
    assert_eq!(body["runnerVersion"], "");
    assert_eq!(body["survey"], json!({ "starts": "no" }));
    assert!(body.get("notes").is_none());
    assert!(body.get("launchArgs").is_none());
}
