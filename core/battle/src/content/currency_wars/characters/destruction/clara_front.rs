//! 克拉拉 S2 前台。4.8.0（1d1c113d0） GridFightRoleStar 110702、GridFightFrontSkill 1107020101–0403。
use crate::{
    content::characters::destruction::clara::{
        apply, change, install_with, register, status, Parameters,
    },
    content::prelude::{
        CharacterBuild, CharacterSetup, CounterFallback, Effect, ModifierKey, SvarogBuild, Target,
    },
    expression::Expression,
    modifiers::{CurrencyWarsProperty, ModifierDefinition, Property, StackMode},
};

pub(crate) use crate::content::characters::destruction::clara::Upgrades;

/// 读取星级对应的面板与倍率，将超级拼装效果接入本体的前台动作。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    svarog: &SvarogBuild,
) -> Result<(), String> {
    let (strength, multiplier) = match input.stars {
        1 => (200., 1.),
        2 => (320., 1.25),
        3 => (2000., 10.),
        _ => return Err("Clara requires 1 to 3 stars".into()),
    };
    scene.set_panel_base(Some(strength), None, 2.25, 0.1)?;
    let upgrades = Upgrades::new(svarog);
    upgrades.register(scene)?;
    let p = Parameters {
        basic: 0.5 * multiplier,
        skill: 0.4 * multiplier,
        talent: 1.5 * multiplier,
        ultimate: 1.8 * multiplier,
        charges: 3.,
        // Avatar_GridFight_S2_Klara_00_Skill02_Phase02 的两组 PerProjectileDamage。
        volley: true,
        // PassiveSkill01_SelectTarget 在原攻击者失效时从存活敌人中补选。
        on_invalid: CounterFallback::RandomEnemy,
        before_counter: upgrades.before_counter(),
        after_skill: upgrades.after_skill(),
    };
    install_with(scene, input, &p, &upgrades)
}

const LUCK: ModifierKey = ModifierKey::new("clara.front.luck");
const VULNERABILITY: ModifierKey = ModifierKey::new("clara.front.vulnerability");
const DEFENSE: ModifierKey = ModifierKey::new("clara.front.defense");

impl Upgrades {
    /// GridFightTraitMazebuffS2 110000031–042。同系列取最高级，天命改读 Lv2。
    /// 1004 由前后台共同入口安装，2006 由史瓦罗的响指指令触发。
    pub(crate) fn new(build: &SvarogBuild) -> Self {
        let ultra = build.has(5001);
        let value = |normal, enhanced| if ultra { enhanced } else { normal };
        let counter_bonus = if build.has(1003) {
            value(1.2, 12.)
        } else if build.has(1002) {
            value(0.8, 8.)
        } else if build.has(1001) {
            value(0.4, 4.)
        } else {
            0.
        };
        let (extra, vulnerability) = if build.has(2003) {
            (value(24., 36.), value(0.5, 5.))
        } else if build.has(2002) {
            (value(12., 24.), value(0.35, 3.5))
        } else if build.has(2001) {
            (value(6., 12.), value(0.2, 2.))
        } else {
            (0., 0.)
        };
        Self {
            counter_bonus,
            coordinated: if build.has(1003) { value(1.5, 15.) } else { 0. },
            luck: if build.has(1005) {
                value(0.02, 0.2)
            } else {
                0.
            },
            energy: if build.has(1006) { value(6., 12.) } else { 0. },
            extra,
            vulnerability,
            auto_skill: build.has(2004),
            defense: if build.has(2005) {
                value(0.08, 0.8)
            } else {
                0.
            },
            ultra,
        }
    }

    fn register(&self, scene: &mut CharacterSetup<'_>) -> Result<(), String> {
        if self.luck > 0. {
            let property = Property::CurrencyWars(CurrencyWarsProperty::LuckyHitDamage);
            register(
                scene,
                LUCK,
                ModifierDefinition {
                    stack_mode: StackMode::AddBySource,
                    max_stacks: 99,
                    ..status(vec![change(property, self.luck)], None)
                },
            )?;
        }
        if self.vulnerability > 0. {
            register(
                scene,
                VULNERABILITY,
                status(
                    vec![change(Property::Vulnerability, self.vulnerability)],
                    Some(if self.ultra { 4 } else { 2 }),
                ),
            )?;
        }
        if self.defense > 0. {
            register(
                scene,
                DEFENSE,
                ModifierDefinition {
                    stack_mode: StackMode::AddBySource,
                    max_stacks: if self.ultra { 6 } else { 3 },
                    ..status(
                        vec![change(Property::DefenseReductionTaken, self.defense)],
                        None,
                    )
                },
            )?;
        }
        Ok(())
    }

    fn before_counter(&self) -> Vec<Effect> {
        let mut effects = Vec::new();
        if self.luck > 0. {
            effects.push(apply(LUCK, Target::SelfUnit));
        }
        if self.energy > 0. {
            effects.push(Effect::RegenerateEnergy {
                amount: Expression::Constant { value: self.energy },
                target: Target::SelfUnit,
            });
        }
        effects
    }

    fn after_skill(&self) -> Vec<Effect> {
        let mut effects = Vec::new();
        if self.vulnerability > 0. {
            effects.push(apply(VULNERABILITY, Target::AllEnemies));
        }
        if self.defense > 0. {
            effects.push(apply(DEFENSE, Target::AllEnemies));
        }
        effects
    }
}
