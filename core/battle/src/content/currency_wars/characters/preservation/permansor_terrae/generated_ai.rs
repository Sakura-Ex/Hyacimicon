// 由 battle-ai-codegen 生成。4.8 back_141402 3cdbbdf70f41c3cc4c3aeac70f42225571c03d866d3daf368d7f2a674ded4755
pub(super) fn weight(carry: f64, need_attack: Option<f64>) -> f64 {
    carry.max(0.).powi(2) * need_attack.unwrap_or(0.1)
}
