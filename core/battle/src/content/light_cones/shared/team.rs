use super::*;
// 按来源回合计时的团队效果。每次刷新复用同一组定义，入场事件只给新实体补发。
// 主人私有属性与队友光环可有不同的叠加方式。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::light_cones) enum Recipients {
    Team,
    Others,
    Opponents,
}

#[derive(Clone)]
pub(in crate::light_cones) struct Window {
    pub(in crate::light_cones) remaining: &'static str,
    pub(in crate::light_cones) recipients: Recipients,
    pub(in crate::light_cones) mode: StackMode,
    pub(in crate::light_cones) changes: Vec<PropertyChange>,
    pub(in crate::light_cones) personal: Vec<PropertyChange>,
}
impl Window {
    pub(in crate::light_cones) fn team(
        remaining: &'static str,
        changes: Vec<PropertyChange>,
    ) -> Self {
        Self {
            remaining,
            recipients: Recipients::Team,
            mode: StackMode::ReplaceBySource,
            changes,
            personal: vec![],
        }
    }
    pub(in crate::light_cones) fn exclusive(mut self, id: LightConeId) -> Self {
        self.mode = unique(id);
        self
    }
    pub(in crate::light_cones) fn personal(mut self, changes: Vec<PropertyChange>) -> Self {
        self.personal = changes;
        self
    }
    pub(in crate::light_cones) fn active(&self) -> Condition {
        compare(value(self.remaining), Comparison::Greater, num(0.))
    }
    pub(in crate::light_cones) fn status(&self, reg: &mut Register<'_>) -> Result<String, String> {
        let mut changes = self.changes.clone();
        changes.push(constant(P::ExcludeFromInheritance, 1.));
        mode_status(reg, "aura", self.mode, None, changes)
    }
    pub(in crate::light_cones) fn personal_id(
        &self,
        reg: &mut Register<'_>,
    ) -> Result<String, String> {
        define(reg, "personal", None, self.personal.clone())
    }
    pub(in crate::light_cones) fn grant(&self, reg: &mut Register<'_>, n: u32) -> Steps {
        let id = self.status(reg)?;
        let mut effects = vec![put(self.remaining, f64::from(n))];
        if !self.personal.is_empty() {
            effects.push(activate(self.personal_id(reg)?, SelfUnit))
        }
        let target = if self.recipients == Recipients::Opponents {
            EnemyAuraRecipients
        } else {
            TeamAuraRecipients
        };
        effects.push(activate(id.clone(), target));
        if self.recipients == Recipients::Others {
            effects.push(remove(&id, SelfUnit))
        }
        Ok(effects)
    }
    pub(in crate::light_cones) fn end(&self, reg: &mut Register<'_>) -> Steps {
        let mut effects = vec![put(self.remaining, 0.), revoke(self.status(reg)?)];
        if !self.personal.is_empty() {
            effects.push(revoke(self.personal_id(reg)?))
        }
        Ok(effects)
    }
    pub(in crate::light_cones) fn begin(&self, n: u32) -> ConeEffect {
        let rule = self.clone();
        ConeEffect {
            priority: -80,
            ..on(E::BattleStart, move |reg| rule.grant(reg, n))
        }
    }
    pub(in crate::light_cones) fn refresh(
        &self,
        event: E,
        condition: Condition,
        n: u32,
    ) -> ConeEffect {
        let rule = self.clone();
        ConeEffect {
            condition: Some(condition),
            ..on(event, move |reg| rule.grant(reg, n))
        }
    }
    pub(in crate::light_cones) fn bind(self, mut listeners: Vec<ConeEffect>) -> Vec<ConeEffect> {
        let turn = self.clone();
        let enter = self.clone();
        let enemy = self.recipients == Recipients::Opponents;
        listeners.push(on(E::TurnEnd, move |reg| {
            Ok(vec![when(
                turn.active(),
                vec![
                    add(turn.remaining, num(-1.)),
                    when(is(turn.remaining, 0.), turn.end(reg)?),
                ],
            )])
        }));
        listeners.push(watch(
            if enemy {
                E::EnemyEntered
            } else {
                E::MemospriteEnter
            },
            move |reg| {
                let id = enter.status(reg)?;
                Ok(vec![when(
                    all(vec![
                        enter.active(),
                        if enemy {
                            hostile()
                        } else {
                            Condition::EventTargetInTeam
                        },
                    ]),
                    vec![activate(id, EventTarget)],
                )])
            },
        ));
        listeners.push(on(E::Death, move |reg| self.end(reg)));
        listeners
    }
}
pub(in crate::light_cones) fn single_friend() -> Condition {
    all(vec![
        Condition::Audience {
            audience: SkillAudience::SingleAlly,
        },
        Condition::EventTargetInTeam,
    ])
}
pub(in crate::light_cones) fn single_character() -> Condition {
    all(vec![single_friend(), Condition::EventTargetIsCharacter])
}
pub(in crate::light_cones) fn allies() -> Condition {
    any(vec![
        single_friend(),
        Condition::Audience {
            audience: SkillAudience::Team,
        },
        Condition::Audience {
            audience: SkillAudience::Caster,
        },
    ])
}
pub(in crate::light_cones) fn attacks(
    basic: bool,
    skill: bool,
    ultimate: bool,
    insert: bool,
    amount: f64,
) -> PropertyChange {
    constant(
        P::DamageBonusForAttacks {
            basic,
            skill,
            ultimate,
            insert,
        },
        amount,
    )
}
pub(in crate::light_cones) fn at_count(
    key: &'static str,
    delta: Expression,
    limit: f64,
    mut effects: Vec<Effect>,
) -> Vec<Effect> {
    effects.insert(0, put(key, 0.));
    vec![
        add(key, delta),
        when(
            compare(value(key), Comparison::GreaterEqual, num(limit)),
            effects,
        ),
    ]
}

// 同一光环从多种属性中选一种，后续入场的单位沿用来源当前激活的那项。
#[derive(Clone)]
pub(in crate::light_cones) struct ChoiceAura {
    pub(in crate::light_cones) id: LightConeId,
    pub(in crate::light_cones) options: Vec<(&'static str, PropertyChange)>,
}
impl ChoiceAura {
    pub(in crate::light_cones) fn keys(
        &self,
        reg: &mut Register<'_>,
    ) -> Result<Vec<String>, String> {
        self.options
            .iter()
            .map(|(key, change)| {
                mode_status(
                    reg,
                    key,
                    unique(self.id),
                    None,
                    vec![change.clone(), constant(P::ExcludeFromInheritance, 1.)],
                )
            })
            .collect()
    }
    pub(in crate::light_cones) fn bind(self, mut listeners: Vec<ConeEffect>) -> Vec<ConeEffect> {
        let current = self.clone();
        listeners.push(watch(E::MemospriteEnter, move |reg| {
            Ok(current
                .keys(reg)?
                .into_iter()
                .map(|id| {
                    when(
                        all(vec![Condition::EventTargetInTeam, has(&id, SelfUnit)]),
                        vec![activate(id, EventTarget)],
                    )
                })
                .collect())
        }));
        listeners.push(on(E::Death, move |reg| {
            Ok(self.keys(reg)?.into_iter().map(revoke).collect())
        }));
        listeners
    }
}

pub(in crate::light_cones) fn elation_count() -> Expression {
    field(FieldValue::PathCount(BattlePath::Elation))
}
