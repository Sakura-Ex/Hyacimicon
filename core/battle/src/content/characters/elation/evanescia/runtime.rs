//! 绯英的能量与好活当赏互转、追击阈值和升格奖励。
use super::*;
use crate::model::performers::{
    registration::*, Context, Counters, Panel, ResourceId, UnitContext, Values,
};

const KEYS: [&str; 9] = [
    "evanescia/charge",
    "evanescia/sync",
    "evanescia/banger",
    "evanescia/overflow",
    "evanescia/echo_progress",
    "evanescia/boost",
    "evanescia/ultimates",
    "evanescia/amplification",
    "evanescia/encore",
];
const CHARGE: ResourceId = ResourceId::new(0);
const SYNC: ResourceId = ResourceId::new(1);
const HELD: ResourceId = ResourceId::new(2);
const OVERFLOW: ResourceId = ResourceId::new(3);
const PROGRESS: ResourceId = ResourceId::new(4);
pub(super) const BOOST: ResourceId = ResourceId::new(5);
const ULTS: ResourceId = ResourceId::new(6);
const AMP: ResourceId = ResourceId::new(7);
const ENCORE: ResourceId = ResourceId::new(8);

/// 登记本场计数器。开场能量最多计入一次追击，已有同名变量时返回错误。
pub(super) fn bind(scene: &mut CharacterSetup<'_>, previous: u32) -> Result<(), String> {
    let energy = scene.unit().initial_energy;
    for (index, key) in KEYS.into_iter().enumerate() {
        let initial = if index == AMP.index() {
            f64::from(previous)
        } else if index == CHARGE.index() {
            energy.min(240.)
        } else {
            0.
        };
        if scene.set_value(key.into(), initial).is_some() {
            return Err(format!("duplicate variable {key}"));
        }
    }
    if energy > 0. {
        let guard = |value| Effect::SetDynamicValue {
            key: KEYS[SYNC.index()].into(),
            value: n(value),
            target: Target::SelfUnit,
        };
        scene.add_opening(
            priority::EnterBattle::BeforeBattle,
            vec![guard(1.), Effect::GainBanger { amount: energy }, guard(0.)],
        );
    }
    let temporary = [OVERFLOW, PROGRESS, BOOST].map(|slot| KEYS[slot.index()]);
    scene.add_persistent_listener(
        Condition::All {
            conditions: vec![
                Condition::Not {
                    condition: Condition::ElationPromoted.into(),
                },
                Condition::Any {
                    conditions: temporary
                        .into_iter()
                        .map(|key| Condition::Compare {
                            left: Expr::Variable { key: key.into() },
                            comparison: Comparison::Greater,
                            right: n(0.),
                        })
                        .collect(),
                },
            ],
        },
        PersistentResponse::Effects {
            id: "evanescia/end_promotion".into(),
            effects: temporary
                .into_iter()
                .map(|key| Effect::SetDynamicValue {
                    key: key.into(),
                    value: n(0.),
                    target: Target::SelfUnit,
                })
                .collect(),
        },
    );
    scene.set_insert_ability_priority(FOX.name(), InsertAbilityPriority::Attack);
    scene.add_persistent_listener(
        Condition::Compare {
            left: Expr::Variable {
                key: KEYS[CHARGE.index()].into(),
            },
            comparison: Comparison::GreaterEqual,
            right: n(240.),
        },
        PersistentResponse::FollowUp { action: FOX.into() },
    );
    Ok(())
}

impl OnAction<Cast> for Evanescia {
    fn handle(&self, ctx: &mut dyn Context, action: Option<&str>, _: Cast) -> Result<(), String> {
        if !ctx.own() {
            return Ok(());
        }
        if action == Some(FOX.name()) {
            let slots = ctx.counters_mut();
            slots[CHARGE] -= 240.;
            if self.rank >= 1 {
                slots[ENCORE] += 1.;
            }
        } else if action == Some(ELATION.name()) && !ctx.in_moment() {
            let slots = ctx.counters_mut();
            slots[ENCORE] = (slots[ENCORE] - 1.).max(0.);
        }
        Ok(())
    }
}

impl Evanescia {
    /// 按行迹、星魂和玩法选择监听器，计数器顺序与装配时的顺序一致。
    pub(crate) fn register(&self) -> Registration<'_> {
        let mut rules = vec![
            Rule::Energy(self),
            Rule::Banger(self),
            Rule::Cast(self),
            Rule::Attack(self),
            Rule::Attribute(Attribute::DefenseIgnore, Scope::Personal, self),
        ];
        if self.rank >= 1 {
            rules.push(Rule::Pending(|values| values.value(ENCORE) >= 1.));
        }
        if self.share_gain {
            rules.push(Rule::TransferBanger {
                fraction: 0.5,
                bonus: if self.rank >= 2 { 0.5 } else { 0. },
            });
        }
        if self.share_expiry || self.rank >= 6 {
            rules.push(Rule::BangerExpired(self));
        }
        if self.rank >= 6 {
            rules.push(Rule::Merrymaking(self));
        }
        if self.wars {
            rules.push(Rule::Values(&[DynamicValueRule {
                id: AMP,
                ultimate_balance: false,
                on_gain: None,
                extend_buffs: None,
                damage_bonus: true,
            }]));
            rules.push(Rule::Amplification(self));
        }
        Registration {
            base: ELATION.name(),
            counters: Some(Counters::new(&KEYS)),
            rules,
        }
    }
}

impl Bonus for Evanescia {
    fn bonus(&self, _: Attribute, panel: Panel, _: &dyn Values) -> f64 {
        let rank = if self.rank >= 4 { 0.15 } else { 0. };
        rank + if !panel.promoted { 0. } else { self.ignore }
    }
}

impl Merrymaking for Evanescia {
    fn merrymaking(&self, _: Option<ActionKind>, values: &dyn Values) -> f64 {
        0.15 + 0.02 * (values.value(HELD).min(1000.) / 100.).floor()
    }
}

/// 在转换期间阻止反向回授。效果返回错误时也恢复先前的转换标记。
fn synchronized(ctx: &mut dyn UnitContext, effect: Effect) -> Result<(), String> {
    let previous = ctx.value(SYNC);
    ctx.write(SYNC, 1.)?;
    let result = ctx.effects(&[effect]);
    ctx.write(SYNC, previous)?;
    result
}

impl OnUnit<Energy> for Evanescia {
    fn handle(&self, ctx: &mut dyn UnitContext, gain: Energy) -> Result<(), String> {
        if !ctx.own() || gain.amount <= 0. {
            return Ok(());
        }
        if ctx.promoted() && gain.overflow > 0. {
            ctx.write(
                OVERFLOW,
                (ctx.value(OVERFLOW) + gain.overflow).min(self.bank_limit),
            )?;
        }
        let actual = gain.amount - gain.overflow;
        if ctx.value(SYNC) == 0. && actual > 0. {
            synchronized(ctx, Effect::GainBanger { amount: actual })?;
        }
        let charge = ctx.value(CHARGE) + gain.amount.min(240.);
        ctx.write(CHARGE, charge)
    }
}

impl OnUnit<Banger> for Evanescia {
    fn handle(&self, ctx: &mut dyn UnitContext, Banger(amount): Banger) -> Result<(), String> {
        if !ctx.own() {
            return Ok(());
        }
        if self.rank >= 6 {
            ctx.write(HELD, ctx.value(HELD) + amount)?;
        }
        if ctx.promoted() {
            let progress = ctx.value(PROGRESS) + amount;
            if progress >= 480. {
                ctx.write(BOOST, self.boost)?;
            }
            ctx.write(PROGRESS, progress % 480.)?;
        }
        if ctx.value(SYNC) == 0. {
            synchronized(
                ctx,
                Effect::RegenerateEnergy {
                    amount: n(amount.min(100.)),
                    target: Target::SelfUnit,
                },
            )?;
        }
        Ok(())
    }
}

fn share(ctx: &mut dyn UnitContext, amount: f64, extra: f64) -> Result<(), String> {
    ctx.effects(&[Effect::GainBanger {
        amount: amount * 0.5,
    }])?;
    if extra > 0. {
        ctx.effects(&[Effect::GainBanger {
            amount: amount * 0.5 * extra,
        }])?;
    }
    Ok(())
}

impl OnUnit<BangerExpired> for Evanescia {
    fn handle(
        &self,
        ctx: &mut dyn UnitContext,
        BangerExpired(amount): BangerExpired,
    ) -> Result<(), String> {
        if ctx.own() {
            if self.rank >= 6 {
                ctx.write(HELD, (ctx.value(HELD) - amount).max(0.))?;
            }
        } else if self.share_expiry {
            share(ctx, amount, if self.rank >= 2 { 1. } else { 0. })?;
        }
        Ok(())
    }
}

/// 终结技所有命中结束后累计增幅，先返还溢出能量，再处理六魂的周期回能。
pub(super) fn finish_ultimate(kit: &Evanescia, ctx: &mut dyn UnitContext) -> Result<(), String> {
    let count = ctx.value(ULTS);
    ctx.write(ULTS, count + 1.)?;
    if kit.wars && count < 10. {
        ctx.write(AMP, ctx.value(AMP) + 1.)?;
    }
    let bank = ctx.value(OVERFLOW);
    if bank > 0. {
        ctx.write(OVERFLOW, 0.)?;
        synchronized(
            ctx,
            Effect::Energy {
                amount: bank,
                target: Target::SelfUnit,
            },
        )?;
    }
    if kit.rank >= 6 && count % 4. == 0. {
        ctx.effects(&[Effect::Energy {
            amount: 120.,
            target: Target::SelfUnit,
        }])?;
    }
    Ok(())
}
