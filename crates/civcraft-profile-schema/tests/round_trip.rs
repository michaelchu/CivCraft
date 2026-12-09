use civcraft_profile_schema::TurnProfile;

#[test]
fn round_trips_and_defaults_missing_fields() {
    let profile: TurnProfile = serde_json::from_str(r#"{"elapsed_seconds":1.5}"#).unwrap();
    assert!(profile.details_recorded);
    assert!(profile.spans.is_empty());
    let text = serde_json::to_string(&profile).unwrap();
    assert!(text.starts_with(r#"{"turn":0,"details_recorded":true,"city_count":0"#));
}
