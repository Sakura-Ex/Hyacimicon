//! 4.7 dfdfe3337 的 AvatarSkillConfig、AvatarServantSkillConfig 和 AvatarRankConfig。
//! 星魂三提升普攻、战技和忆灵天赋，星魂五提升终结技、天赋和忆灵技。
use crate::model::*;
use crate::{
    elements::{DamageElement, Element},
    expression::Expression,
};

fn n(value: f64) -> Expression {
    Expression::Constant { value }
}
const THUNDER: DamageElement = DamageElement::Fixed {
    element: Element::Thunder,
};
// 以常规每级增量的四分之一计步，升到 7–10 级每次多一步。
fn growth(level: u8) -> f64 {
    let upgrades = f64::from(level) - 1.;
    4. * upgrades + (upgrades - 5.).clamp(0., 4.)
}

impl AglaeaBuild {
    fn effective_talent(self) -> u8 {
        self.talent_level + 2 * u8::from(self.eidolons >= 5)
    }

    /// 140204 的生命继承比例和固定生命，前四次升级每次多一步。
    pub(crate) fn sprite_hp(self) -> (f64, f64) {
        let upgrades = f64::from(self.effective_talent()) - 1.;
        let steps = 4. * upgrades + upgrades.min(4.);
        ((880. + 11. * steps) / 2000., 180. + 13.5 * steps)
    }

    pub(crate) fn sprite_speed_per_stack(self) -> f64 {
        let level = self.memosprite_talent_level + u8::from(self.eidolons >= 3);
        (220. + 11. * (f64::from(level) - 1.)) / 5.
    }

    pub(crate) fn owner_speed_per_stack(self) -> f64 {
        let level = self.ultimate_level + 2 * u8::from(self.eidolons >= 5);
        (80. + growth(level)) / 800.
    }

    pub(crate) fn skill_heal_ratio(self) -> f64 {
        let level = self.skill_level + 2 * u8::from(self.eidolons >= 3);
        (200. + 5. * growth(level)) / 800.
    }

    pub(crate) fn thread(self) -> Effect {
        if self.talent_level == Self::default().talent_level {
            return thread(self.eidolons);
        }
        thread_at(self.effective_talent())
    }

    pub(crate) fn technique_effects(self) -> Vec<Effect> {
        if self.break_damage.is_none() {
            return technique();
        }
        self.segment(1., 20., Target::AllEnemies, AttackType::Maze)
    }

    fn segment(
        self,
        ratio: f64,
        amount: f64,
        target: Target,
        attack_type: AttackType,
    ) -> Vec<Effect> {
        let mut effects = vec![Effect::ElementalDamage {
            scale: Scale::Attack,
            ratio: n(ratio),
            flat: n(0.),
            element: THUNDER,
            attack_type,
            can_crit: true,
            target,
        }];
        if let Some(break_damage) = self.break_damage {
            effects.push(Effect::ElementalToughness {
                amount,
                element: Element::Thunder,
                ignore_weakness: 0.,
                efficiency: 0.,
                super_break: None,
                break_damage,
                target,
            });
        }
        effects
    }
}

// 保留试用配置入口，供使用星魂数和默认秘技的引擎调用。
pub(crate) fn thread(eidolons: u8) -> Effect {
    thread_at(
        AglaeaBuild {
            eidolons,
            ..Default::default()
        }
        .effective_talent(),
    )
}

fn thread_at(level: u8) -> Effect {
    let ratio = (240. + 9. * growth(level)) / 2000.;
    // Avatar_Aglaea_00_Ability:4625，AglaeaBomb 为 Pursued。
    Effect::AdditionalDamage {
        scale: Scale::Attack,
        ratio: n(ratio),
        flat: n(0.),
        element: THUNDER,
        attack_type: AttackType::Pursued,
        can_crit: true,
        target: Target::AbilityTarget,
        counts_as_hit: false,
    }
}

pub(crate) fn technique() -> Vec<Effect> {
    AglaeaBuild::default().segment(1., 20., Target::AllEnemies, AttackType::Maze)
}

fn hits(build: AglaeaBuild, main: f64, side: f64, parts: &[(f64, f64)]) -> Vec<Effect> {
    let segment = |ratio, amount, target| build.segment(ratio, amount, target, AttackType::Direct);
    let mut effects = Vec::new();
    for &(m, s) in parts {
        effects.extend(segment(main * m, 10. * m, Target::AbilityTarget));
        if s > 0. {
            effects.push(Effect::WithTargets {
                selection: TargetSelection {
                    area: TargetArea::Splash,
                    ..TargetSelection::new(TargetSide::Opposing)
                },
                effects: segment(side * s, 5. * s, Target::ContextTarget),
            });
        }
    }
    effects
}

pub(crate) fn actions(build: AglaeaBuild, id: &str, energy: f64) -> (Vec<Action>, Action) {
    // 普攻和忆灵技均从五份起步，每升一级增加一份。
    let basic = 4. + f64::from(build.basic_level + u8::from(build.eidolons >= 3));
    let spirit = 4. + f64::from(build.memosprite_skill_level + u8::from(build.eidolons >= 5));
    let action = |name: &str, kind, sp_cost, sp_gain, energy_gain, effects| Action {
        id: name.into(),
        kind,
        sp_cost,
        sp_gain,
        energy_gain,
        energy_cost: if kind == ActionKind::Ultimate {
            energy
        } else {
            0.
        },
        effects,
    };
    let pair = |parts: &[(f64, f64)]| hits(build, basic / 5., 9. * basic / 100., parts);
    let owner = vec![
        action(AGLAEA_SKILL, ActionKind::Skill, 1, 0, 20., vec![]),
        action(
            AGLAEA_BASIC,
            ActionKind::Basic,
            0,
            1,
            20.,
            hits(build, basic / 10., 0., &[(0.2, 0.), (0.2, 0.), (0.6, 0.)]),
        ),
        action(
            AGLAEA_ENHANCED_BASIC,
            ActionKind::Basic,
            0,
            0,
            20.,
            vec![
                Effect::AttackInstance {
                    effects: pair(&[(0.25, 0.25); 4]),
                },
                Effect::LinkedAttackInstance {
                    memosprite: id.into(),
                    effects: pair(&[(1., 1.)]),
                },
            ],
        ),
        action(AGLAEA_ULTIMATE, ActionKind::Ultimate, 0, 0, 5., vec![]),
    ];
    let sprite = action(
        GARMENTMAKER_SKILL,
        ActionKind::Skill,
        0,
        0,
        0.,
        hits(
            build,
            11. * spirit / 100.,
            33. * spirit / 500.,
            &[(0.3, 0.), (0.3, 0.), (0.1, 0.25), (0.1, 0.25), (0.2, 0.5)],
        ),
    );
    (owner, sprite)
}
