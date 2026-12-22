//! 建场绑定参演实例，分派时检查存活与行动权限。
use super::*;
use crate::characters::elation::runtime::Counters;
pub(super) use crate::characters::elation::runtime::Event;
#[expect(deprecated, reason = "绑定与分派三个旧欢愉监听器")]
use crate::characters::elation::runtime::{
    AttackBonus, Context, Panel, Performer, Support, Values,
};

#[expect(deprecated, reason = "仅隔离旧绑定的 Clone 派生引用")]
type LegacyPerformerRef<'a> = &'a dyn Performer;

#[derive(Clone, Copy)]
pub(super) struct Binding<'a> {
    pub(super) owner: usize,
    pub(super) rules: LegacyPerformerRef<'a>,
    pub(super) attack_bonus: Option<&'a dyn AttackBonus>,
    pub(super) field: Option<ModifierId>,
    pub(super) support: Support,
    team_modifier: Option<&'static Effect>,
}

fn validate_owner(s: &Scenario, owner: usize, base: &str) -> Result<(), String> {
    let unit = &s.allies[owner];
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

#[expect(deprecated, reason = "建场校验旧监听器的动作、状态与变量")]
pub(super) fn bind<'a>(
    s: &'a Scenario,
    units: &mut [state::CombatUnit<'a>],
    modifiers: &super::modifier_index::ModifierIndex<'_>,
) -> Result<Vec<Binding<'a>>, String> {
    let mut bindings = Vec::new();
    for (source, rules, support) in s.mechanics.performer_listeners() {
        let owner = match source {
            PerformerOwner::Id(id) => s
                .participants()
                .find_map(|(i, u)| (u.id == id).then_some(i))
                .ok_or_else(|| format!("invalid performer owner {id:?}"))?,
            PerformerOwner::Index(i) => i,
        };
        let unit = units.get_mut(owner).ok_or_else(|| {
            format!(
                "invalid dynamic value rule owner {owner}: out of bounds for {} allies",
                s.allies.len()
            )
        })?;
        let id = unit.spec.id;
        if unit.absent {
            return Err(format!(
                "invalid dynamic value rule owner {owner}: {id:?} is not a participant"
            ));
        }
        validate_owner(s, owner, rules.base())?;
        let field = rules.field();
        if let Some(key) = field {
            if !s.mechanics.modifier_definitions.contains_key(key) {
                return Err(format!("missing performer field {id:?}/{key}"));
            }
        }
        let team_modifier = rules.team_modifier();
        if let Some(effect) = team_modifier {
            match effect {
                Effect::AddModifier {
                    id,
                    stacks: crate::expression::Expression::Constant { value },
                    target: Target::AllAllies,
                } if *value == 1. && s.mechanics.modifier_definitions.contains_key(id) => {}
                _ => return Err(format!("invalid performer team modifier for {id:?}")),
            }
        }
        if let Some(state) = rules.counters() {
            unit.dynamic_values.bind(id, state)?;
        }
        if let Some(balance) = &mut unit.ultimate_resource {
            if let Some(resource) = balance
                .dynamic_key()
                .and_then(|key| unit.dynamic_values.resolve(key))
            {
                balance.storage = state::BalanceStorage::Bound(resource);
            }
        }
        if let Some(config) = rules.unit_rules() {
            for rule in config.values.iter().filter(|rule| rule.ultimate_balance) {
                if !matches!(unit.ultimate_resource.map(|b| b.storage), Some(state::BalanceStorage::Bound(resource)) if resource == rule.id)
                {
                    return Err(format!(
                        "invalid dynamic value rule owner {owner}: missing resource {id:?}/{}",
                        unit.dynamic_values.name(rule.id)
                    ));
                }
            }
            // 开战面板尚未计入变量，初值已封顶时首击也要重算。
            if config.values.iter().any(|rule| rule.damage_bonus) {
                unit.modifiers.currency_wars_revision += 1;
            }
            unit.unit_rules = Some(config);
        }
        bindings.push(Binding {
            owner,
            rules,
            attack_bonus: rules.attack_bonus(),
            field: field.map(|name| modifiers.known(name)),
            support,
            team_modifier,
        });
    }
    Ok(bindings)
}

pub(super) struct Slots<'a> {
    pub(super) unit: &'a state::CombatUnit<'a>,
}
impl Values for Slots<'_> {
    fn counters(&self) -> Option<&Counters> {
        self.unit.dynamic_values.bound.as_deref()
    }
}

struct Dispatch<'s, 'a, F> {
    state: &'s mut State<'a, F>,
    binding: Binding<'a>,
    actor: usize,
    action: &'s str,
}

impl<F> Values for Dispatch<'_, '_, F> {
    fn counters(&self) -> Option<&Counters> {
        self.state.units[self.binding.owner]
            .dynamic_values
            .bound
            .as_deref()
    }
}

impl<F: DamageFormula> Context for Dispatch<'_, '_, F> {
    fn counters_mut(&mut self) -> &mut Counters {
        self.state.units[self.binding.owner]
            .dynamic_values
            .bound
            .as_deref_mut()
            .expect("bound performer")
    }
    fn own(&self) -> bool {
        self.actor == self.binding.owner
    }
    fn front(&self) -> bool {
        self.state.units[self.actor].on_row(BattleRow::Front)
    }
    fn in_moment(&self) -> bool {
        self.state.independents.moment_damage.is_some()
    }
    fn promoted(&self) -> bool {
        self.state.elation_promoted(self.binding.owner)
    }
    fn enhanced(&self) -> bool {
        self.state
            .input
            .mechanics
            .aha
            .as_ref()
            .is_some_and(|s| s.extended_manifold)
    }
    fn gain_banger(&mut self, amount: f64) -> Result<(), String> {
        self.state.gain_banger(self.binding.owner, amount)
    }
    fn boost_moment_speed(&mut self, amount: f64) -> Result<(), String> {
        self.state.boost_moment_speed(amount)
    }
    fn gain_punchlines(&mut self, amount: f64) -> Result<(), String> {
        self.state.gain_punchlines(self.action, amount)
    }
    fn add_team_modifier(&mut self) -> Result<(), String> {
        let effect = self
            .binding
            .team_modifier
            .ok_or("undeclared performer modifier")?;
        self.state.apply_effects(
            self.binding.owner,
            self.action,
            std::slice::from_ref(effect),
        )
    }
}

impl<F: DamageFormula> State<'_, F> {
    pub(super) fn performer_panel(
        &self,
        actor: usize,
        binding: &Binding<'_>,
        field_active: bool,
    ) -> Panel {
        let owner = binding.owner;
        let u = &self.units[actor];
        Panel {
            own: actor == owner,
            enemy: !u.ally,
            field_active,
            grants_team_speed: binding.support.grants_team_speed,
            front: u.on_row(BattleRow::Front),
            speed: u.axis.map_or(u.unmodified_speed, |a| self.axes[a].speed),
            base_speed: self
                .input
                .mechanics
                .base_speed
                .get(u.spec.id)
                .copied()
                .unwrap_or(u.spec.stats.speed),
            promoted: self.elation_promoted(owner),
            enhanced: self
                .input
                .mechanics
                .aha
                .as_ref()
                .is_some_and(|s| s.extended_manifold),
        }
    }

    pub(super) fn performer_values(&self, binding: &Binding<'_>) -> Slots<'_> {
        Slots {
            unit: &self.units[binding.owner],
        }
    }

    #[expect(deprecated, reason = "读取旧监听器的面板加成")]
    pub(super) fn performer_attribute(&self, actor: usize, stat: Attribute, mut bonus: f64) -> f64 {
        for binding in &self.performers {
            let owner = binding.owner;
            if binding.field.is_none()
                && binding.rules.affects(stat)
                && binding.rules.applies(
                    actor == owner,
                    !self.units[actor].ally,
                    self.units[owner].alive(),
                )
            {
                bonus += binding.rules.bonus(
                    stat,
                    self.performer_panel(actor, binding, false),
                    &self.performer_values(binding),
                );
            }
        }
        bonus
    }

    #[expect(deprecated, reason = "分派旧欢愉事件")]
    pub(super) fn performer_event(
        &mut self,
        actor: usize,
        action: &str,
        event: Event,
    ) -> Result<(), String> {
        if !self.units[actor].ally || self.is_opening_event(actor) {
            return Ok(());
        }
        for index in 0..self.performers.len() {
            let binding = self.performers[index];
            if !self.units[binding.owner].alive()
                || (matches!(event, Event::Cast(_)) && actor != binding.owner)
            {
                continue;
            }
            binding.rules.on_event(
                &mut Dispatch {
                    state: self,
                    binding,
                    actor,
                    action,
                },
                action,
                event,
            )?;
        }
        Ok(())
    }

    #[expect(deprecated, reason = "施放时检查旧欢愉技替换")]
    pub(super) fn performance_index(
        &self,
        actor: usize,
        index: ActionId,
    ) -> Result<ActionId, String> {
        let unit = &self.units[actor];
        let actions = &unit.spec.actions;
        if actions.get(index).kind != ActionKind::Elation {
            return Ok(index);
        }
        for binding in &self.performers {
            if binding.owner != actor || !unit.alive() {
                continue;
            }
            if let Some(id) = binding.rules.replacement(
                &actions.get(index).id,
                &self.performer_values(binding),
                self.independents.moment_damage.is_some(),
            ) {
                return actions
                    .find(id, |a| a.kind == ActionKind::Elation)
                    .ok_or_else(|| "missing enhanced performance".into());
            }
        }
        Ok(index)
    }

    #[expect(deprecated, reason = "检查砂金·戏浪的待施放次数")]
    pub(super) fn pending_performance(&self) -> Result<Option<(usize, ActionId)>, String> {
        for binding in &self.performers {
            let i = binding.owner;
            let unit = &self.units[i];
            if !unit.alive()
                || !binding.rules.pending(&self.performer_values(binding))
                || !self.can_act(i)
            {
                continue;
            }
            let index = unit
                .spec
                .actions
                .find(binding.rules.base(), |a| a.kind == ActionKind::Elation)
                .ok_or("missing threshold performance")?;
            // 替换后检查权限。受限的请求保留到实际施放，继续检查后续持有者。
            if let Some(action) = self.moment_action(i, index)? {
                return Ok(Some((i, action)));
            }
        }
        Ok(None)
    }
}
