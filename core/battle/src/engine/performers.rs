//! 建场绑定参演实例，分派时检查存活与行动权限。
use super::*;
pub(super) use crate::model::performers::registration::*;
use crate::model::performers::{AttackBonus, Context, Counters, Panel, Values};
use std::collections::BTreeMap;

/// 每个事件保留登记顺序。回调前复制持有者和只读引用，允许效果嵌套派发。
type Actions<'a, E> = Vec<(UnitId, &'a dyn OnAction<E>)>;
type Reactions<'a, E> = Vec<(UnitId, &'static str, &'a dyn OnUnit<E>)>;
type Check = fn(&dyn Values) -> bool;
type Permission = fn(&str, &dyn Values) -> bool;
type Immunity = fn(StatusKind, &dyn Values) -> bool;
type FieldBonus<'a> = (UnitId, ModifierId, f64, Option<&'a dyn Bonus>);

/// 同一单位的个人规则共用一个索引项。同类规则重复登记时沿用最后一项。
#[derive(Default, Clone, Copy)]
pub(super) struct PersonalRules<'a> {
    /// 未登记参演的角色没有编号，压轴持有者也不参与按编号转移好活。
    pub(super) number: Option<u32>,
    modifier: Option<&'static Effect>,
    replace: Option<&'a dyn Replacement>,
    pub(super) borrow: f64,
    pub(super) points: Option<&'a dyn MomentPoints>,
    pub(super) merry: Option<&'a dyn Merrymaking>,
    pub(super) allows: Option<Permission>,
    pub(super) immune: Option<Immunity>,
    pub(super) critical: Option<&'a dyn Critical>,
    pub(super) special: Option<&'a dyn SpecialAttack>,
}

/// 建场后只读。属性按查询键分组，个人规则按实例查找，团队规则按登记顺序执行。
#[derive(Default)]
pub(super) struct Index<'a> {
    attributes: BTreeMap<Attribute, Vec<(UnitId, Scope, &'a dyn Bonus)>>,
    pub(super) fields: BTreeMap<Attribute, Vec<FieldBonus<'a>>>,
    pub(super) attacks: Vec<(UnitId, &'a dyn AttackBonus)>,
    personal: BTreeMap<UnitId, PersonalRules<'a>>,
    cast: Actions<'a, Cast>,
    attack_end: Actions<'a, AttackEnd>,
    action_end: Actions<'a, ActionEnd>,
    pending: Vec<(UnitId, &'static str, Check)>,
    pub(super) after: Vec<(UnitId, f64)>,
    pub(super) team_speed: bool,
    pub(super) defense: Vec<(UnitId, f64)>,
    pub(super) multiplier: Vec<(UnitId, f64)>,
    pub(super) extra: Vec<(UnitId, Option<Scope>, f64)>,
    pub(super) weakness: Option<fn(f64) -> f64>,
    unit_cast: Reactions<'a, Cast>,
    punchlines: Reactions<'a, Punchlines>,
    banger: Reactions<'a, Banger>,
    energy: Reactions<'a, Energy>,
    pub(super) transfers: Vec<(UnitId, f64, f64)>,
    banger_expired: Reactions<'a, BangerExpired>,
    spent: Reactions<'a, Spent>,
    control: Reactions<'a, Control>,
    pub(super) resume: Vec<(UnitId, Continuation)>,
}

impl<'a> Index<'a> {
    pub(super) fn personal(&self, owner: UnitId) -> PersonalRules<'a> {
        self.personal.get(&owner).copied().unwrap_or_default()
    }

    pub(super) fn bonus_mask(&self) -> u32 {
        self.attributes
            .keys()
            .chain(self.fields.keys())
            .fold(0, |mask, &stat| mask | (1 << stat as u8))
    }
}

// 列表借用到本次取值为止，复制出的处理器引用随场景存活。
type ActionHandlers<E> = for<'s, 'a> fn(&'s Index<'a>) -> &'s Actions<'a, E>;
type UnitHandlers<E> = for<'s, 'a> fn(&'s Index<'a>) -> &'s Reactions<'a, E>;

/// 动作事件只通知存活的持有者，施放时进一步限定为本人。
pub(super) trait ActionSignal: Copy {
    const HANDLERS: ActionHandlers<Self>;
    const OWNER_ONLY: bool = false;
}
impl ActionSignal for Cast {
    const HANDLERS: ActionHandlers<Self> = |index| &index.cast;
    const OWNER_ONLY: bool = true;
}
impl ActionSignal for AttackEnd {
    const HANDLERS: ActionHandlers<Self> = |index| &index.attack_end;
}
impl ActionSignal for ActionEnd {
    const HANDLERS: ActionHandlers<Self> = |index| &index.action_end;
}

/// 单位事件默认通知所有存活的持有者。施放和控制允许持有者已退场。
pub(super) trait UnitSignal: Copy {
    const HANDLERS: UnitHandlers<Self>;
    const OWNER_ONLY: bool = false;
    const LIVING_ONLY: bool = true;
}
impl UnitSignal for Cast {
    const HANDLERS: UnitHandlers<Self> = |index| &index.unit_cast;
    const OWNER_ONLY: bool = true;
    const LIVING_ONLY: bool = false;
}
impl UnitSignal for Banger {
    const HANDLERS: UnitHandlers<Self> = |index| &index.banger;
    const OWNER_ONLY: bool = true;
}
impl UnitSignal for Energy {
    const HANDLERS: UnitHandlers<Self> = |index| &index.energy;
    const OWNER_ONLY: bool = true;
}
impl UnitSignal for BangerExpired {
    const HANDLERS: UnitHandlers<Self> = |index| &index.banger_expired;
}
impl UnitSignal for Punchlines {
    const HANDLERS: UnitHandlers<Self> = |index| &index.punchlines;
}
impl UnitSignal for Spent {
    const HANDLERS: UnitHandlers<Self> = |index| &index.spent;
}
impl UnitSignal for Control {
    const HANDLERS: UnitHandlers<Self> = |index| &index.control;
    const LIVING_ONLY: bool = false;
}

pub(super) fn bind<'a>(
    s: &'a Scenario,
    units: &mut [state::CombatUnit<'a>],
    modifiers: &super::modifier_index::ModifierIndex<'_>,
) -> Result<Index<'a>, String> {
    let mut index = Index::default();
    let rules = &s.mechanics;
    let roster = rules
        .aha_moment
        .as_ref()
        .map(|m| m.performers.as_slice())
        .unwrap_or_default();
    // 手写场景也可以只登记参演顺序。沿用查找首项的规则，重复编号由时刻校验报告。
    for performer in roster {
        let personal = index.personal.entry(performer.owner).or_default();
        personal.number.get_or_insert(performer.number);
    }
    for (owner, registration) in Bindings::listeners(&rules.characters) {
        let Some(ally) = s.allies.get(owner.index()) else {
            return Err(format!("invalid performer owner {owner}"));
        };
        let unit = &mut units[owner];
        let id = unit.spec.rule_id;
        if unit.absent {
            return Err(format!(
                "invalid dynamic value rule owner {owner}: {id:?} is not a participant"
            ));
        }
        let base = registration.base;
        let has_skill = ally
            .actions
            .iter()
            .any(|a| a.kind == ActionKind::Elation && a.id == base);
        let registered = roster
            .iter()
            .any(|p| p.owner == ally.id && p.action == base);
        if !has_skill || !registered {
            return Err(format!(
                "invalid dynamic value rule owner {owner}: {:?} does not own and perform {base:?}",
                ally.id
            ));
        }
        let personal = index.personal.entry(owner).or_default();
        for rule in registration.rules {
            match rule {
                Rule::Attribute(stat, scope, bonus) => index
                    .attributes
                    .entry(stat)
                    .or_default()
                    .push((owner, scope, bonus)),
                Rule::Field(key, stat, share, bonus) => {
                    if !rules.modifier_definitions.contains_key(key) {
                        return Err(format!("missing performer field {id:?}/{key}"));
                    }
                    let field = modifiers.known(key);
                    index
                        .fields
                        .entry(stat)
                        .or_default()
                        .push((owner, field, share, bonus));
                }
                Rule::TeamModifier(effect) => {
                    match effect {
                        Effect::AddModifier {
                            id,
                            stacks: crate::expression::Expression::Constant { value },
                            target: Target::AllAllies,
                        } if *value == 1. && rules.modifier_definitions.contains_key(id) => {}
                        _ => return Err(format!("invalid performer team modifier for {id:?}")),
                    }
                    personal.modifier = Some(effect);
                }
                Rule::Cast(h) => index.cast.push((owner, h)),
                Rule::AttackEnd(h) => index.attack_end.push((owner, h)),
                Rule::ActionEnd(h) => index.action_end.push((owner, h)),
                Rule::AttackBonus(h) => index.attacks.push((owner, h)),
                Rule::Pending(h) => index.pending.push((owner, base, h)),
                Rule::Replace(h) => personal.replace = Some(h),
                Rule::AfterMoment(n) => index.after.push((owner, n)),
                Rule::TeamSpeed => index.team_speed = true,
                Rule::DefenseIgnore(n) => index.defense.push((owner, n)),
                Rule::ExtraMultiplier(n) => index.multiplier.push((owner, n)),
                Rule::TeamMerrymaking(n) => index.extra.push((owner, None, n)),
                Rule::ScopedMerrymaking(scope, n) => index.extra.push((owner, Some(scope), n)),
                Rule::BasicBorrow(n) => personal.borrow = n,
                Rule::Weakness(f) => index.weakness = Some(f),
                Rule::Values(v) => unit.value_rules = v,
                Rule::Amplification(h) => unit.amplification = Some(h),
                Rule::Allows(h) => personal.allows = Some(h),
                Rule::Immune(h) => personal.immune = Some(h),
                Rule::Critical(h) => personal.critical = Some(h),
                Rule::MomentPoints(h) => personal.points = Some(h),
                Rule::Merrymaking(h) => personal.merry = Some(h),
                Rule::UnitCast(h) => index.unit_cast.push((owner, base, h)),
                Rule::Punchlines(h) => index.punchlines.push((owner, base, h)),
                Rule::Banger(h) => index.banger.push((owner, base, h)),
                Rule::Energy(h) => index.energy.push((owner, base, h)),
                Rule::TransferBanger { fraction, bonus } => {
                    index.transfers.push((owner, fraction, bonus))
                }
                Rule::BangerExpired(h) => index.banger_expired.push((owner, base, h)),
                Rule::Spent(h) => index.spent.push((owner, base, h)),
                Rule::Control(h) => index.control.push((owner, base, h)),
                Rule::Continue(h) => index.resume.push((owner, h)),
                Rule::Attack(h) => personal.special = Some(h),
            }
        }
        unit.bind_counters(id, registration.counters, rules)?;
        for rule in unit.value_rules.iter().filter(|rule| rule.ultimate_balance) {
            if unit
                .field_balance(state::ValueField::Counter(rule.id))
                .is_none()
            {
                return Err(format!(
                    "invalid dynamic value rule owner {owner}: missing resource {id:?}/{}",
                    unit.dynamic_values.resource_key(rule.id)
                ));
            }
        }
        // 开战面板尚未计入变量，初值已封顶时首击也要重算。
        if unit.value_rules.iter().any(|rule| rule.damage_bonus) {
            unit.modifiers.invalidate_currency_wars();
        }
    }
    Ok(index)
}

impl Values for state::CombatUnit<'_> {
    fn counters(&self) -> Option<&Counters> {
        self.dynamic_values.bound.as_ref()
    }
}

struct Dispatch<'s, 'a, F> {
    state: &'s mut State<'a, F>,
    owner: UnitId,
    actor: UnitId,
    action: EffectOrigin<'s>,
    pending: Option<Counters>,
}

impl<F> Values for Dispatch<'_, '_, F> {
    fn counters(&self) -> Option<&Counters> {
        self.pending
            .as_ref()
            .or_else(|| self.state.units[self.owner].counters())
    }
}

impl<F: DamageFormula> Dispatch<'_, '_, F> {
    /// 交给可重入动作前先移走本次副本，返回后从新余额继续。
    fn flush(&mut self) -> Result<(), String> {
        if let Some(counters) = self.pending.take() {
            self.state
                .write_values(|write| write.performer_counters(self.owner, &counters))?;
        }
        Ok(())
    }
}

impl<F: DamageFormula> Context for Dispatch<'_, '_, F> {
    fn counters_mut(&mut self) -> &mut Counters {
        self.pending.get_or_insert_with(|| {
            self.state.units[self.owner]
                .counters()
                .expect("bound performer")
                .clone()
        })
    }
    fn own(&self) -> bool {
        self.actor == self.owner
    }
    fn front(&self) -> bool {
        self.state.units[self.actor].on_row(BattleRow::Front)
    }
    fn in_moment(&self) -> bool {
        self.state.independents.moment_damage.is_some()
    }
    fn promoted(&self) -> bool {
        self.state.elation_promoted(self.owner)
    }
    fn enhanced(&self) -> bool {
        self.state.rules().extended_manifold()
    }
    fn gain_banger(&mut self, amount: f64) -> Result<(), String> {
        self.flush()?;
        self.state.gain_banger(self.owner, amount)
    }
    fn boost_moment_speed(&mut self, amount: f64) -> Result<(), String> {
        self.flush()?;
        self.state.boost_moment_speed(amount)
    }
    fn gain_punchlines(&mut self, amount: f64) -> Result<(), String> {
        self.flush()?;
        self.state
            .gain_punchlines(Some(self.owner), self.action, amount)
    }
    fn add_team_modifier(&mut self) -> Result<(), String> {
        self.flush()?;
        let rules = self.state.listeners.performers.personal(self.owner);
        let effect = rules.modifier.ok_or("undeclared performer modifier")?;
        self.state
            .apply_effects(self.owner, self.action, std::slice::from_ref(effect))
    }
}

impl<'a, F: DamageFormula> State<'a, F> {
    /// 伙伴联动和参演面板共用场景白值，缺省时采用角色配置速度。
    pub(super) fn base_speed(&self, actor: UnitId) -> f64 {
        let spec = &self.units[actor].spec;
        self.rules()
            .base_speed
            .get(&spec.rule_id)
            .copied()
            .unwrap_or(spec.stats.speed)
    }

    pub(super) fn panel_speed(&self, actor: UnitId) -> f64 {
        let unit = &self.units[actor];
        unit.axis
            .map_or(unit.unmodified_speed, |i| self.axes[i].speed)
    }

    pub(super) fn performer_panel(&self, actor: UnitId, owner: UnitId) -> Panel {
        let u = &self.units[actor];
        Panel {
            own: actor == owner,
            enemy: !u.ally,
            front: u.on_row(BattleRow::Front),
            speed: self.panel_speed(actor),
            base_speed: self.base_speed(actor),
            promoted: self.elation_promoted(owner),
            punchlines: self.punchlines(),
            enhanced: self.rules().extended_manifold(),
        }
    }

    /// 个人常驻项跟随本人。团队项要求来源存活，并按本次结算时的阵位筛选受益者。
    pub(super) fn performer_applies(&self, actor: UnitId, owner: UnitId, scope: Scope) -> bool {
        let target = &self.units[actor];
        let matches = match scope {
            Scope::Personal => return actor == owner,
            Scope::Enemies => !target.ally,
            Scope::Allies => target.ally,
            Scope::AlliesExceptRow(row) => target.ally && !target.on_row(row),
        };
        matches && self.units[owner].alive()
    }

    /// 只读取该属性的来源。自身常驻项保留退场后的面板语义。
    pub(super) fn performer_attribute(
        &self,
        actor: UnitId,
        stat: Attribute,
        mut bonus: f64,
    ) -> f64 {
        if let Some(entries) = self.listeners.performers.attributes.get(&stat) {
            for &(owner, scope, rule) in entries {
                if self.performer_applies(actor, owner, scope) {
                    bonus +=
                        rule.bonus(stat, self.performer_panel(actor, owner), &self.units[owner]);
                }
            }
        }
        bonus
    }

    /// 施放只通知本人，两个结束事件也通知队友。嵌套效果可能改变下一位来源的存活状态。
    pub(super) fn performer_event<E: ActionSignal + 'a>(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        event: E,
    ) -> Result<(), String> {
        if !self.units[actor].ally || self.is_opening_event(actor) {
            return Ok(());
        }
        let handlers = E::HANDLERS;
        for i in 0..handlers(&self.listeners.performers).len() {
            let (owner, handler) = handlers(&self.listeners.performers)[i];
            if !self.units[owner].alive() || (E::OWNER_ONLY && owner != actor) {
                continue;
            }
            let mut dispatch = Dispatch {
                state: self,
                owner,
                actor,
                action,
                pending: None,
            };
            handler.handle(&mut dispatch, action.action(), event)?;
            dispatch.flush()?;
        }
        Ok(())
    }

    pub(super) fn performance_index(
        &self,
        actor: UnitId,
        index: ActionId,
    ) -> Result<ActionId, String> {
        let unit = &self.units[actor];
        let actions = &unit.spec.actions;
        let action = actions.get(index);
        if action.kind != ActionKind::Elation || !unit.alive() {
            return Ok(index);
        }
        let Some(rule) = self.listeners.performers.personal(actor).replace else {
            return Ok(index);
        };
        let in_moment = self.independents.moment_damage.is_some();
        match rule.replacement(&action.id, unit, in_moment) {
            Some(id) => actions
                .find(id, |a| a.kind == ActionKind::Elation)
                .ok_or_else(|| "missing enhanced performance".into()),
            None => Ok(index),
        }
    }

    pub(super) fn pending_performance(&self) -> Result<Option<(UnitId, ActionId)>, String> {
        for &(id, base, pending) in &self.listeners.performers.pending {
            let unit = &self.units[id];
            if !unit.alive() || !pending(unit) || !self.can_act(id) {
                continue;
            }
            let index = unit
                .spec
                .actions
                .find(base, |a| a.kind == ActionKind::Elation)
                .ok_or("missing threshold performance")?;
            // 替换后检查权限。受限的请求保留到实际施放，继续检查后续持有者。
            if let Some(action) = self.moment_action(id, index)? {
                return Ok(Some((id, action)));
            }
        }
        Ok(None)
    }
}

#[cfg(all(test, feature = "diagnostics"))]
mod tests {
    use super::*;
    use crate::model::performers::{AttackContext, SkillAttack};

    #[test]
    fn performer_flushes_before_reward_and_resumes_from_the_nested_balance() -> Result<(), String> {
        use crate::expression::Expression;
        use crate::model::performers::ResourceId;
        const COUNT: ResourceId = ResourceId::new(0);
        struct Award;
        impl OnAction<Cast> for Award {
            fn handle(
                &self,
                ctx: &mut dyn Context,
                _: Option<&str>,
                _: Cast,
            ) -> Result<(), String> {
                ctx.counters_mut()[COUNT] += 1.;
                assert_eq!(ctx.value(COUNT), 2.);
                ctx.gain_punchlines(1.)?;
                assert_eq!(ctx.value(COUNT), 7.);
                ctx.counters_mut()[COUNT] += 1.;
                Ok(())
            }
        }
        let owner = UnitId(0);
        let mut scene = crate::diagnostics::ScenarioFile::from_slice(include_bytes!(
            "../../examples/duel.json"
        ))
        .unwrap()
        .battle;
        scene
            .mechanics
            .dynamic_values
            .insert(owner, [("count".into(), 1.)].into());
        let set = |key: &str, value| Effect::SetDynamicValue {
            key: key.into(),
            target: Target::SelfUnit,
            value,
        };
        scene.mechanics.register_trigger(Trigger::new(
            owner,
            BattleEvent::PunchlinesGained,
            vec![
                set(
                    "before",
                    Expression::Variable {
                        key: "count".into(),
                    },
                ),
                set("count", Expression::Constant { value: 7. }),
            ],
        ));
        let mut state = State::new(State::prepare(&scene, StandardDamage)?, 1, false);
        state.units[owner].bind_counters(
            owner,
            Some(Counters::new(&["count"])),
            &scene.mechanics,
        )?;
        let mut index = Index::default();
        index.cast.push((owner, &Award));
        state.listeners.performers = std::sync::Arc::new(index);
        state.performer_event(owner, "award".into(), Cast(scene.allies[0].actions[0].kind))?;
        assert_eq!(
            state.units[owner].dynamic_values.get(&"before".into()),
            Some(&2.)
        );
        assert_eq!(state.units[owner].value(COUNT), 8.);
        Ok(())
    }

    struct ToughnessAttack;

    impl SpecialAttack for ToughnessAttack {
        fn attack(
            &self,
            ctx: &mut dyn AttackContext,
            _: Option<&str>,
            _: SkillAttack,
        ) -> Result<(), String> {
            let break_damage = BreakDamage {
                level_multiplier: 1.,
                stance_unit: 10.,
                break_effect: 0.,
            };
            let target = Target::AllEnemies;
            ctx.toughness(Element::Fire, 2., break_damage, target)?;
            ctx.effects(&[Effect::ElementalToughness {
                amount: 3.,
                element: Element::Fire,
                ignore_weakness: 0.,
                efficiency: 0.,
                super_break: None,
                break_damage,
                target,
            }])
        }
    }

    #[test]
    fn only_explicit_toughness_effects_emit_hooks_during_a_performer_hit() {
        let mut scene = crate::diagnostics::ScenarioFile::from_slice(include_bytes!(
            "../../examples/duel.json"
        ))
        .unwrap()
        .battle;
        let (owner, enemy) = (UnitId(0), UnitId(1));
        scene.waves[0][0].stats.toughness_broken = false;
        scene.mechanics.toughness.insert(enemy, 10.);
        scene.mechanics.max_toughness.insert(enemy, 10.);
        scene
            .mechanics
            .natural_weaknesses
            .insert(enemy, vec![Element::Fire]);
        for (point, amount) in [
            (EffectKind::ElementalToughness.on_start(), 1.),
            (EffectKind::ElementalToughness.on_end(), 10.),
        ] {
            scene.mechanics.register_trigger(Trigger::new(
                owner,
                point,
                vec![Effect::Energy {
                    amount,
                    target: Target::SelfUnit,
                }],
            ));
        }
        let mut state = State::new(State::prepare(&scene, StandardDamage).unwrap(), 1, false);
        let mut index = Index::default();
        index.personal.entry(owner).or_default().special = Some(&ToughnessAttack);
        state.listeners.performers = std::sync::Arc::new(index);
        state
            .apply_effect(owner, "basic".into(), &Effect::PerformerSequence)
            .unwrap();
        assert_eq!(state.units[enemy].toughness, 5.);
        assert_eq!(state.units[owner].energy, 11.);
    }

    struct RewardExpiry;

    impl OnUnit<BangerExpired> for RewardExpiry {
        fn handle(
            &self,
            context: &mut dyn crate::model::performers::UnitContext,
            event: BangerExpired,
        ) -> Result<(), String> {
            assert!(context.own() && event.0 > 0.);
            context.effects(&[Effect::Energy {
                amount: 5.,
                target: Target::SelfUnit,
            }])
        }
    }

    fn performer_scene(owner: UnitId) -> Scenario {
        let mut scene = crate::diagnostics::ScenarioFile::from_slice(include_bytes!(
            "../../examples/duel.json"
        ))
        .unwrap()
        .battle;
        let actions = &mut scene.allies[0].actions;
        actions.push(Action {
            id: "show".into(),
            kind: ActionKind::Elation,
            ..actions[0].clone()
        });
        scene.mechanics.aha_moment = Some(AhaMoment {
            speed: 1.,
            base_damage: 1.,
            performers: vec![AhaPerformer {
                owner,
                action: "show".into(),
                promoted_action: None,
                number: 1,
            }],
            ..Default::default()
        });
        scene
    }

    #[test]
    fn banger_commit_is_independent_of_a_unit_listener() -> Result<(), String> {
        use crate::expression::Expression;
        use crate::modifiers::{ModifierDefinition, PropertyChange, StackMode};
        struct Empty;
        impl OnUnit<Banger> for Empty {
            fn handle(
                &self,
                _: &mut dyn crate::model::performers::UnitContext,
                _: Banger,
            ) -> Result<(), String> {
                Ok(())
            }
        }

        let owner = UnitId(0);
        let mut scene = performer_scene(owner);
        scene.allies[0].stats.max_hp = 1000.;
        scene.mechanics.modifier_definitions.insert(
            "threshold".into(),
            ModifierDefinition {
                stack_mode: StackMode::AddBySource,
                max_stacks: 1,
                lifetime: None,
                properties: vec![
                    PropertyChange {
                        property: Property::conversion(Attribute::Speed),
                        value: Expression::TargetBanger {
                            target: Target::SelfUnit,
                        },
                    },
                    PropertyChange {
                        property: Property::MaxHpRatioAboveSpeed { threshold: 150 },
                        value: Expression::Constant { value: 0.5 },
                    },
                ],
            },
        );
        for listen in [false, true] {
            let mut state = State::new(State::prepare(&scene, StandardDamage)?, 1, false);
            state.spawn_moment()?;
            if listen {
                let mut index = Index::default();
                index.banger.push((owner, "show", &Empty));
                state.listeners.performers = std::sync::Arc::new(index);
            }
            state.apply_effect(
                owner,
                "basic".into(),
                &Effect::AddModifier {
                    id: "threshold".into(),
                    target: Target::SelfUnit,
                    stacks: Expression::Constant { value: 1. },
                },
            )?;
            assert_eq!(state.units[owner].health.max_hp, 1000.);
            state.gain_banger(owner, 100.)?;
            assert_eq!(state.units[owner].health.max_hp, 1500.);
        }
        Ok(())
    }

    #[test]
    fn turn_clock_publishes_after_listener_expiry_even_without_turn_responses() {
        let owner = UnitId(0);
        let energy = [None, Some(2), Some(3)].map(|duration| {
            let mut scene = performer_scene(owner);
            if let Some(duration) = duration {
                scene.mechanics.register_trigger(Trigger {
                    uses: 1,
                    expires_on: Some(BattleEvent::TurnEnd),
                    duration,
                    ..Trigger::new(
                        owner,
                        BattleEvent::EnergyGained,
                        vec![Effect::Energy {
                            amount: 20.,
                            target: Target::SelfUnit,
                        }],
                    )
                });
            }
            let mut state = State::new(State::prepare(&scene, StandardDamage).unwrap(), 1, false);
            state.spawn_moment().unwrap();
            let mut index = Index::default();
            index.banger_expired.push((owner, "expiry", &RewardExpiry));
            state.listeners.performers = std::sync::Arc::new(index);
            // 开场好活在第二次本人回合结束时到期。
            for _ in 0..2 {
                state
                    .dispatch(BattleEvent::TurnEnd, Some(owner), None)
                    .unwrap();
            }
            state.units[owner].energy
        });
        assert_eq!(energy, [5., 5., 25.]);
    }

    struct ReadPoints;

    impl Bonus for ReadPoints {
        fn bonus(&self, _: Attribute, panel: Panel, _: &dyn Values) -> f64 {
            panel.punchlines
        }
    }

    #[test]
    fn attribute_and_merrymaking_follow_current_row_and_provider_life() {
        let mut scene = crate::diagnostics::ScenarioFile::from_slice(include_bytes!(
            "../../examples/duel.json"
        ))
        .unwrap()
        .battle;
        let (owner, ally, enemy) = (UnitId(0), UnitId(1), UnitId(2));
        let mut other = scene.allies[0].clone();
        other.id = ally;
        scene.allies.push(other);
        scene.waves[0][0].id = enemy;
        let mut state = State::new(State::prepare(&scene, StandardDamage).unwrap(), 1, false);
        let scope = Scope::AlliesExceptRow(BattleRow::Back);
        let mut index = Index::default();
        index
            .attributes
            .insert(Attribute::Elation, vec![(owner, scope, &ReadPoints)]);
        index
            .extra
            .extend([(owner, None, 0.25), (owner, Some(scope), 0.5)]);
        state.listeners.performers = std::sync::Arc::new(index);
        state
            .gain_punchlines(Some(owner), "test".into(), 3.)
            .unwrap();
        for (position, eligible) in [
            (
                BattlePosition::Line {
                    row: BattleRow::Front,
                    slot: 1,
                },
                true,
            ),
            (
                BattlePosition::Line {
                    row: BattleRow::Back,
                    slot: 0,
                },
                false,
            ),
            (BattlePosition::Beyond, true),
        ] {
            state.units[ally.index()].position = Some(position);
            assert_eq!(
                state.performer_attribute(ally, Attribute::Elation, 0.),
                if eligible { 3. } else { 0. }
            );
            assert_eq!(
                state.elation_multiplier(ally, 0.),
                if eligible { 1.75 } else { 1.25 }
            );
        }
        assert_eq!(state.performer_attribute(enemy, Attribute::Elation, 0.), 0.);
        assert_eq!(state.elation_multiplier(enemy, 0.), 1.25);
        state.units[owner.index()].fixture_hp(0.);
        assert_eq!(state.performer_attribute(ally, Attribute::Elation, 0.), 0.);
        assert_eq!(state.elation_multiplier(ally, 0.), 1.);
        assert!(state.performer_applies(owner, owner, Scope::Personal));
    }
}
