use cargohold::ConditionArgs;

// Not ported yet: live-preview/fields/link.ts:84
//
// (_, siblingData) => siblingData?.type === 'reference'
pub fn reference_condition(_: ConditionArgs) -> bool {
    true
}

// Not ported yet: live-preview/fields/link.ts:93
//
// (_, siblingData) => siblingData?.type === 'custom'
pub fn url_condition(_: ConditionArgs) -> bool {
    true
}
