//! 每次命中的临时输入。独立攻击从空白输入开始，外层在子效果返回后继续使用原值。
use super::*;

#[derive(Clone, Copy, Default)]
pub(in crate::engine) struct DamageContext {
    pub(in crate::engine) element: Option<Element>,
    pub(in crate::engine) attack_type: Option<AttackType>,
}

impl DamageContext {
    pub(in crate::engine) fn new(element: Option<Element>, attack_type: AttackType) -> Self {
        Self {
            element,
            attack_type: Some(attack_type),
        }
    }
}

impl<F: DamageFormula> State<'_, F> {
    pub(in crate::engine) fn with_damage_context<T>(
        &mut self,
        context: DamageContext,
        run: impl FnOnce(&mut Self) -> Result<T, String>,
    ) -> Result<T, String> {
        let previous = std::mem::replace(&mut self.damage_context, context);
        let result = run(self);
        self.damage_context = previous;
        result
    }
}
