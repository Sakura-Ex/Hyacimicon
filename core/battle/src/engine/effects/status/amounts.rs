//! 每次施加共用一组已求值的层数、增量、上限和寿命。
use super::*;
use crate::model::InitialStacks;

impl ModifierOptions {
    pub(super) fn amounts(
        &self,
        stacks: &Expression,
        definition: &ModifierDefinition,
        mut value: impl FnMut(&Expression) -> Result<f64, String>,
    ) -> Result<ModifierAmounts, String> {
        if self.stack_increment.is_some() && !definition.stack_mode.accumulates() {
            return Err("modifier stack increment requires an accumulating stack mode".into());
        }
        if self.duration_ticks.is_some() && definition.lifetime.is_none() {
            return Err("modifier duration requires a lifetime event".into());
        }
        if self.lifetime_step.is_some() && definition.lifetime.is_none() {
            return Err("modifier lifetime step requires a lifetime event".into());
        }
        let positive = |n: f64, name: &str| {
            if !(1.0..=f64::from(u32::MAX)).contains(&n) || n.fract() != 0.0 {
                return Err(format!("modifier {name} must be a positive u32 integer"));
            }
            Ok(n as u32)
        };
        let max_stacks = self
            .max_stacks
            .as_ref()
            .map(|e| positive(value(e)?, "stack cap"))
            .transpose()?;
        let stack_increment = self
            .stack_increment
            .as_ref()
            .map(|e| {
                let n = value(e)?;
                if !(-10_000.0..=10_000.0).contains(&n) || n.fract() != 0.0 {
                    return Err(String::from(
                        "modifier stack increment must be an integer in -10000..10000",
                    ));
                }
                Ok(n as i32)
            })
            .transpose()?;
        let count = match self.initial_stacks {
            InitialStacks::Declared => value(stacks)?,
            InitialStacks::Increment => f64::from(
                stack_increment
                    .ok_or("initial stacks from increment require an explicit stack increment")?,
            ),
        };
        let lower = if self.skip_nonpositive_initial || stack_increment.is_some() {
            -10_000.
        } else {
            1.
        };
        if !(lower..=10_000.).contains(&count) || count.fract() != 0. {
            return Err(format!(
                "modifier stacks must be an integer in {lower}..10000"
            ));
        }
        let duration_ticks = self
            .duration_ticks
            .as_ref()
            .map(|e| positive(value(e)?, "duration"))
            .transpose()?;
        Ok(ModifierAmounts {
            // 非正初值保留到逐人判断。只有复用旧层数时才可继续。
            stacks: count.max(0.) as u32,
            max_stacks,
            stack_increment,
            duration_ticks,
        })
    }
}
