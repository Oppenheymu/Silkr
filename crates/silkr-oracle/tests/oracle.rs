#[test]
fn links_the_fixed_point_reference_sdk() {
    assert_eq!(silkr_oracle::oracle::sdk_version(), c"1.0.9");
}
