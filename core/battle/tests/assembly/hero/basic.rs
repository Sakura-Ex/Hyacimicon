use super::*;

impl Hero {
    pub(super) fn basic(&self) -> Action {
        action(
            "hit",
            vec![
                self.vars.recorded.set(self.vars.count.read()),
                damage(100., Target::AbilityTarget),
            ],
        )
    }
}
