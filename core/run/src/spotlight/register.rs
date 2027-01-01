//! 确认时将固定属性和参战奖励绑定到共同效果系统。
use super::{SpotlightOption, catalog::Rule};
use crate::{
    RunState,
    effect::{
        Effect, EffectHandle, EffectSource, MemberRule, MemberTarget, Modifier, Participation,
        Trigger,
    },
    route::session::MemberBonuses,
};

impl Rule {
    fn passive(self) -> MemberBonuses {
        let mut b = MemberBonuses::ZERO;
        match self {
            Rule::DrySea => {
                b.damage = 35;
                b.power = 70;
            }
            Rule::Motivator => b.speed = 20,
            Rule::Eye => b.speed = 120,
            Rule::Usurper => b.lucky_damage = 35,
            Rule::Giant => b.original_damage_bonus = 100,
            Rule::Lucky => b.lucky_chance = 45,
            Rule::LuckyHero => b.lucky_chance = 20,
            Rule::Turbo | Rule::SpeedExpert => b.speed = 20,
            Rule::Guardian | Rule::Treasure => {
                b.healing = 20;
                b.shield = 20;
            }
            Rule::BasicElite => {
                b.damage = 30;
                b.basic_damage = 50;
            }
            Rule::SkillElite => {
                b.damage = 30;
                b.skill_damage = 50;
            }
            Rule::Reaper => b.damage = 12,
            Rule::FrontExpert => b.front_power = 40,
            Rule::BackExpert => b.back_power = 40,
            Rule::Ultimate => {
                b.damage = 30;
                b.ultimate_damage = 50;
            }
            Rule::Doctor => {
                b.healing = 40;
                b.shield = 40;
            }
            Rule::Party => b.speed = 25,
            Rule::Memory => b.power = 50,

            _ => {}
        }
        b
    }
    fn participation(self) -> Option<Participation> {
        Some(match self {
            Rule::Refresh | Rule::Advanced => Participation::Refreshes(1),
            Rule::Salary => Participation::Gold(2),
            Rule::Scholar => Participation::Xp(2),
            Rule::Elite => Participation::Xp(4),
            _ => return None,
        })
    }

    pub(super) fn bind(
        self,
        run: &mut RunState,
        selected: SpotlightOption,
        target: MemberTarget,
    ) -> EffectHandle {
        let bonuses = selected.bonuses.saturating_add(self.passive());
        let member = Effect::Modify(Modifier::Member(MemberRule::Targeted { target, bonuses }));
        let income = self
            .participation()
            .map(|reward| Effect::On(Trigger::Participated(target, reward)));
        let bank = [
            Effect::Modify(Modifier::InterestCap(8)),
            Effect::Modify(Modifier::RefreshPerInterest(15)),
        ];
        let extra = if self == Rule::Dream { &bank[..] } else { &[] };
        run.bind_effects(
            EffectSource::Spotlight(selected.id),
            std::iter::once(&member).chain(income.as_ref()).chain(extra),
        )
    }
}
