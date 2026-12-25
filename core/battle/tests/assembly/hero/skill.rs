use super::*;

impl Hero {
    pub(super) fn skill(&self) -> Action {
        Action {
            kind: ActionKind::Skill,
            ..action(
                "skill",
                vec![
                    self.vars.recorded.set(Expression::Add {
                        left: Box::new(self.vars.count.read()),
                        right: Box::new(Expression::Constant { value: 1. }),
                    }),
                    damage(10., Target::AbilityTarget),
                ],
            )
        }
    }
}
