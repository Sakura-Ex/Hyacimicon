//! 建场绑定参演实例，分派时检查存活与行动权限。
use super::*;
pub(super) use crate::model::performers::registration::*;
use crate::model::performers::{AttackBonus, Context, Counters, Panel, Values};
use std::collections::BTreeMap;

/// 每个事件保留登记顺序。回调前复制持有者和只读引用，允许效果嵌套派发。
pub(super) type Actions<'a, E> = Vec<(UnitId, &'a dyn OnAction<E>)>;
pub(super) type Reactions<'a, E> = Vec<(UnitId, &'static str, &'a dyn OnUnit<E>)>;
type Check = fn(&dyn Values) -> bool;
type Permission = fn(&str, &dyn Values) -> bool;
type Immunity = fn(StatusKind, &dyn Values) -> bool;
type FieldBonus<'a> = (UnitId, ModifierId, f64, Option<&'a dyn Bonus>);

/// 建场后只读。属性按查询键分组，个人规则按实例查找，团队规则按登记顺序执行。
#[derive(Default)]
pub(super) struct Index<'a> {
    attributes: BTreeMap<Attribute, Vec<(UnitId, Scope, &'a dyn Bonus)>>,
    pub(super) fields: BTreeMap<Attribute, Vec<FieldBonus<'a>>>,
    pub(super) attacks: Vec<(UnitId, &'a dyn AttackBonus)>,
    modifiers: BTreeMap<UnitId, &'static Effect>,
    pub(super) cast: Actions<'a, Cast>,
    pub(super) attack_end: Actions<'a, AttackEnd>,
    pub(super) action_end: Actions<'a, ActionEnd>,
    pending: Vec<(UnitId, &'static str, Check)>,
    replace: BTreeMap<UnitId, &'a dyn Replacement>,
    pub(super) after: Vec<(UnitId, f64)>,
    pub(super) team_speed: bool,
    pub(super) defense: Vec<(UnitId, f64)>,
    pub(super) multiplier: Vec<(UnitId, f64)>,
    pub(super) extra: Vec<(UnitId, Option<Scope>, f64)>,
    pub(super) borrow: BTreeMap<UnitId, f64>,
    pub(super) weakness: Option<fn(f64) -> f64>,
    pub(super) allows: BTreeMap<UnitId, Permission>,
    pub(super) immune: BTreeMap<UnitId, Immunity>,
    pub(super) critical: BTreeMap<UnitId, &'a dyn Critical>,
    pub(super) points: BTreeMap<UnitId, &'a dyn MomentPoints>,
    pub(super) merry: BTreeMap<UnitId, &'a dyn Merrymaking>,
    pub(super) unit_cast: Reactions<'a, Cast>,
    pub(super) punchlines: Reactions<'a, Punchlines>,
    pub(super) banger: Reactions<'a, Banger>,
    pub(super) energy: Reactions<'a, Energy>,
    pub(super) transfers: Vec<(UnitId, f64, f64)>,
    pub(super) banger_expired: Reactions<'a, BangerExpired>,
    pub(super) spent: Reactions<'a, Spent>,
    pub(super) control: Reactions<'a, Control>,
    pub(super) resume: Vec<(UnitId, Continuation)>,
    pub(super) special: BTreeMap<UnitId, &'a dyn SpecialAttack>,
}

impl Index<'_> {
    pub(super) fn bonus_mask(&self) -> u32 {
        self.attributes
            .keys()
            .chain(self.fields.keys())
            .fold(0, |mask, &stat| mask | (1 << stat as u8))
    }
}

/// 事件类型固定对应的处理器和来源范围，派发点只传入事件数据。
pub(super) trait ActionSignal: Copy {
    const OWNER_ONLY: bool;
    fn handlers<'s, 'a>(index: &'s Index<'a>) -> &'s Actions<'a, Self>;
}
impl ActionSignal for Cast {
    const OWNER_ONLY: bool = true;
    fn handlers<'s, 'a>(index: &'s Index<'a>) -> &'s Actions<'a, Self> {
        &index.cast
    }
}
impl ActionSignal for AttackEnd {
    const OWNER_ONLY: bool = false;
    fn handlers<'s, 'a>(index: &'s Index<'a>) -> &'s Actions<'a, Self> {
        &index.attack_end
    }
}
impl ActionSignal for ActionEnd {
    const OWNER_ONLY: bool = false;
    fn handlers<'s, 'a>(index: &'s Index<'a>) -> &'s Actions<'a, Self> {
        &index.action_end
    }
}

fn validate_owner(s: &Scenario, owner: UnitId, base: &str) -> Result<(), String> {
    let unit = &s.allies[owner.index()];
    let has_skill = unit
        .actions
        .iter()
        .any(|a| a.kind == ActionKind::Elation && a.id == base);
    let registered = s.mechanics.aha_moment.as_ref().is_some_and(|moment| {
        moment
            .performers
            .iter()
            .any(|p| p.owner == unit.id && p.action == base)
    });
    if !has_skill || !registered {
        return Err(format!(
            "invalid dynamic value rule owner {owner}: {:?} does not own and perform {base:?}",
            unit.id
        ));
    }
    Ok(())
}

pub(super) fn bind<'a>(
    s: &'a Scenario,
    units: &mut [state::CombatUnit<'a>],
    modifiers: &super::modifier_index::ModifierIndex<'_>,
) -> Result<Index<'a>, String> {
    let mut index = Index::default();
    let listeners = Bindings::listeners(&s.mechanics.characters);
    for (owner, registration) in listeners {
        if owner.index() >= s.allies.len() {
            return Err(format!("invalid performer owner {owner}"));
        }
        let unit = &mut units[owner.index()];
        let id = unit.spec.rule_id;
        if unit.absent {
            return Err(format!(
                "invalid dynamic value rule owner {owner}: {id:?} is not a participant"
            ));
        }
        let base = registration.base;
        validate_owner(s, owner, base)?;
        for rule in registration.rules {
            match rule {
                Rule::Attribute(stat, scope, bonus) => index
                    .attributes
                    .entry(stat)
                    .or_default()
                    .push((owner, scope, bonus)),
                Rule::Field(key, stat, share, bonus) => {
                    if !s.mechanics.modifier_definitions.contains_key(key) {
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
                        } if *value == 1. && s.mechanics.modifier_definitions.contains_key(id) => {}
                        _ => return Err(format!("invalid performer team modifier for {id:?}")),
                    }
                    index.modifiers.insert(owner, effect);
                }
                Rule::Cast(h) => index.cast.push((owner, h)),
                Rule::AttackEnd(h) => index.attack_end.push((owner, h)),
                Rule::ActionEnd(h) => index.action_end.push((owner, h)),
                Rule::AttackBonus(h) => index.attacks.push((owner, h)),
                Rule::Pending(h) => index.pending.push((owner, base, h)),
                Rule::Replace(h) => {
                    index.replace.insert(owner, h);
                }
                Rule::AfterMoment(n) => index.after.push((owner, n)),
                Rule::TeamSpeed => index.team_speed = true,
                Rule::DefenseIgnore(n) => index.defense.push((owner, n)),
                Rule::ExtraMultiplier(n) => index.multiplier.push((owner, n)),
                Rule::TeamMerrymaking(n) => index.extra.push((owner, None, n)),
                Rule::ScopedMerrymaking(scope, n) => index.extra.push((owner, Some(scope), n)),
                Rule::BasicBorrow(n) => {
                    index.borrow.insert(owner, n);
                }
                Rule::Weakness(f) => index.weakness = Some(f),
                Rule::Values(v) => unit.value_rules = v,
                Rule::Amplification(h) => unit.amplification = Some(h),
                Rule::Allows(h) => {
                    index.allows.insert(owner, h);
                }
                Rule::Immune(h) => {
                    index.immune.insert(owner, h);
                }
                Rule::Critical(h) => {
                    index.critical.insert(owner, h);
                }
                Rule::MomentPoints(h) => {
                    index.points.insert(owner, h);
                }
                Rule::Merrymaking(h) => {
                    index.merry.insert(owner, h);
                }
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
                Rule::Attack(h) => {
                    index.special.insert(owner, h);
                }
            }
        }
        if let Some(state) = registration.counters {
            unit.dynamic_values.bind(id, state)?;
        }
        // 计数器绑定成功后，按场景数字键解析一次。后续付款和观测直接使用资源编号。
        if let Some(balance) = &mut unit.ultimate_resource {
            if let Some(resource) = s
                .mechanics
                .resources
                .get(&id)
                .and_then(|r| r.dynamic_key.as_ref())
                .and_then(|key| unit.dynamic_values.resolve(key))
            {
                balance.storage = state::BalanceStorage::Bound(resource);
            }
        }
        if !unit.value_rules.is_empty() {
            for rule in unit.value_rules.iter().filter(|rule| rule.ultimate_balance) {
                if !matches!(unit.ultimate_resource.map(|b| b.storage), Some(state::BalanceStorage::Bound(resource)) if resource == rule.id)
                {
                    return Err(format!(
                        "invalid dynamic value rule owner {owner}: missing resource {id:?}/{}",
                        unit.dynamic_values.resource_key(rule.id)
                    ));
                }
            }
            // 开战面板尚未计入变量，初值已封顶时首击也要重算。
            if unit.value_rules.iter().any(|rule| rule.damage_bonus) {
                unit.modifiers.currency_wars_revision += 1;
            }
        }
    }
    Ok(index)
}

pub(super) struct Slots<'a> {
    pub(super) unit: &'a state::CombatUnit<'a>,
}
impl Values for Slots<'_> {
    fn counters(&self) -> Option<&Counters> {
        self.unit.dynamic_values.bound.as_ref()
    }
}

struct Dispatch<'s, 'a, F> {
    state: &'s mut State<'a, F>,
    owner: UnitId,
    actor: UnitId,
    action: crate::engine::EffectOrigin<'s>,
}

impl<F> Values for Dispatch<'_, '_, F> {
    fn counters(&self) -> Option<&Counters> {
        self.state.units[self.owner.index()]
            .dynamic_values
            .bound
            .as_ref()
    }
}

impl<F: DamageFormula> Context for Dispatch<'_, '_, F> {
    fn counters_mut(&mut self) -> &mut Counters {
        self.state.units[self.owner.index()]
            .dynamic_values
            .bound
            .as_mut()
            .expect("bound performer")
    }
    fn own(&self) -> bool {
        self.actor == self.owner
    }
    fn front(&self) -> bool {
        self.state.units[self.actor.index()].on_row(BattleRow::Front)
    }
    fn in_moment(&self) -> bool {
        self.state.independents.moment_damage.is_some()
    }
    fn promoted(&self) -> bool {
        self.state.elation_promoted(self.owner)
    }
    fn enhanced(&self) -> bool {
        self.state.input.mechanics.extended_manifold()
    }
    fn gain_banger(&mut self, amount: f64) -> Result<(), String> {
        self.state.gain_banger(self.owner, amount)
    }
    fn boost_moment_speed(&mut self, amount: f64) -> Result<(), String> {
        self.state.boost_moment_speed(amount)
    }
    fn gain_punchlines(&mut self, amount: f64) -> Result<(), String> {
        self.state
            .gain_punchlines(Some(self.owner), self.action, amount)
    }
    fn add_team_modifier(&mut self) -> Result<(), String> {
        let effect = self
            .state
            .listeners
            .performers
            .modifiers
            .get(&self.owner)
            .copied()
            .ok_or("undeclared performer modifier")?;
        self.state
            .apply_effects(self.owner, self.action, std::slice::from_ref(effect))
    }
}

impl<'a, F: DamageFormula> State<'a, F> {
    pub(super) fn performer_panel(&self, actor: UnitId, owner: UnitId) -> Panel {
        let u = &self.units[actor.index()];
        Panel {
            own: actor == owner,
            enemy: !u.ally,
            front: u.on_row(BattleRow::Front),
            speed: u.axis.map_or(u.unmodified_speed, |a| self.axes[a].speed),
            base_speed: self
                .input
                .mechanics
                .base_speed
                .get(&u.spec.rule_id)
                .copied()
                .unwrap_or(u.spec.stats.speed),
            promoted: self.elation_promoted(owner),
            punchlines: self.punchlines(),
            enhanced: self.input.mechanics.extended_manifold(),
        }
    }

    pub(super) fn performer_values(&self, owner: UnitId) -> Slots<'_> {
        Slots {
            unit: &self.units[owner.index()],
        }
    }

    /// 个人常驻项跟随本人。团队项要求来源存活，并按本次结算时的阵位筛选受益者。
    pub(super) fn performer_applies(&self, actor: UnitId, owner: UnitId, scope: Scope) -> bool {
        let target = &self.units[actor.index()];
        let matches = match scope {
            Scope::Personal => return actor == owner,
            Scope::Enemies => !target.ally,
            Scope::Allies => target.ally,
            Scope::AlliesExceptRow(row) => target.ally && !target.on_row(row),
        };
        matches && self.units[owner.index()].alive()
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
                    bonus += rule.bonus(
                        stat,
                        self.performer_panel(actor, owner),
                        &self.performer_values(owner),
                    );
                }
            }
        }
        bonus
    }

    /// 施放只通知本人，两个结束事件也通知队友。嵌套效果可能改变下一位来源的存活状态。
    pub(super) fn performer_event<E: ActionSignal + 'a>(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        event: E,
    ) -> Result<(), String> {
        if !self.units[actor.index()].ally || self.is_opening_event(actor) {
            return Ok(());
        }
        for i in 0..E::handlers(&self.listeners.performers).len() {
            let (owner, handler) = E::handlers(&self.listeners.performers)[i];
            if !self.units[owner.index()].alive() || (E::OWNER_ONLY && owner != actor) {
                continue;
            }
            handler.handle(
                &mut Dispatch {
                    state: self,
                    owner,
                    actor,
                    action,
                },
                action.action(),
                event,
            )?;
        }
        Ok(())
    }

    pub(super) fn performance_index(
        &self,
        actor: UnitId,
        index: ActionId,
    ) -> Result<ActionId, String> {
        let unit = &self.units[actor.index()];
        let actions = &unit.spec.actions;
        if actions.get(index).kind != ActionKind::Elation {
            return Ok(index);
        }
        if let Some(rule) = self
            .listeners
            .performers
            .replace
            .get(&actor)
            .filter(|_| unit.alive())
        {
            if let Some(id) = rule.replacement(
                &actions.get(index).id,
                &self.performer_values(actor),
                self.independents.moment_damage.is_some(),
            ) {
                return actions
                    .find(id, |a| a.kind == ActionKind::Elation)
                    .ok_or_else(|| "missing enhanced performance".into());
            }
        }
        Ok(index)
    }

    pub(super) fn pending_performance(&self) -> Result<Option<(UnitId, ActionId)>, String> {
        for &(id, base, pending) in &self.listeners.performers.pending {
            let unit = &self.units[id.index()];
            if !unit.alive() || !pending(&self.performer_values(id)) || !self.can_act(id) {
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
        state.independents.punchlines = 3.;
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
        state.units[owner.index()].hp = 0.;
        assert_eq!(state.performer_attribute(ally, Attribute::Elation, 0.), 0.);
        assert_eq!(state.elation_multiplier(ally, 0.), 1.);
        assert!(state.performer_applies(owner, owner, Scope::Personal));
    }
}
