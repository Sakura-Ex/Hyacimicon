//! 欢愉命途与基础角色。
pub(crate) mod aha;
pub(crate) mod aventurine_sp;
pub(crate) mod evanescia;
pub(crate) mod pearl;
pub(crate) mod silver_wolf_999;
pub(crate) mod sparxie;
pub(crate) mod trailblazer;
pub(crate) mod yao_guang;

#[cfg(test)]
mod registration_tests {
    use super::{silver_wolf_999::SilverWolf999, yao_guang::YaoGuang};
    use crate::content::prelude::{CharacterBuild, UnitId};
    use crate::model::performers::registration::Rule;

    #[test]
    fn a_field_and_an_attack_bonus_do_not_subscribe_to_action_events() {
        let yao = YaoGuang::base(&CharacterBuild::new(UnitId(0), 1502));
        let registration = yao.register();
        assert!(registration.counters.is_none());
        assert!(registration
            .rules
            .iter()
            .any(|r| matches!(r, Rule::Field(..))));
        assert!(registration
            .rules
            .iter()
            .any(|r| matches!(r, Rule::AttackBonus(_))));
        assert!(!registration.rules.iter().any(|r| matches!(
            r,
            Rule::Cast(_) | Rule::AttackEnd(_) | Rule::ActionEnd(_) | Rule::UnitCast(_)
        )));
    }

    #[test]
    fn wolf_registers_trace_and_rank_rules_independently_and_only_once() {
        let mut build = CharacterBuild::new(UnitId(0), 1506);
        for rank in [0, 3, 4, 5, 6] {
            for enabled in [false, true] {
                build.eidolons = rank;
                build.traces.b2 = enabled;
                let kit = SilverWolf999::base(&build);
                let rules = kit.register().rules;
                let count =
                    |accept: fn(&Rule<'_>) -> bool| rules.iter().filter(|r| accept(r)).count();
                assert_eq!(
                    count(|r| matches!(r, Rule::UnitCast(_))),
                    usize::from(enabled)
                );
                assert_eq!(
                    count(|r| matches!(r, Rule::MomentPoints(_))),
                    usize::from(rank >= 4)
                );
                assert_eq!(
                    count(|r| matches!(r, Rule::Weakness(_))),
                    usize::from(rank >= 6)
                );
                assert_eq!(count(|r| matches!(r, Rule::Punchlines(_))), 1);
            }
        }
    }
}
