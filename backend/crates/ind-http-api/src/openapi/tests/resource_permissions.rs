mod catalogue;
mod contract_tests;
mod validation;

pub(super) fn validate_public_contract(spec: &serde_json::Value) {
    validation::validate_permission_contracts(spec).expect("public API permission contract");
}
