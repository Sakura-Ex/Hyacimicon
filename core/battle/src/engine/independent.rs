//! 独立行动实体由本场战斗登记。轴位负责排期，实体持有机制状态。
use super::declarations::Declaration;
use super::*;
use starskiff::StarskiffState;
use std::collections::HashMap;
use std::sync::Arc;

mod phase;

/// 固定声明地址供绑定和登记共用。
pub(super) static MOMENT_NAME: &str = MOMENT_AXIS;
pub(super) static COUNTDOWN_NAME: &str = "$countdown";

/// 建场时按名称统一编号，执行时按原声明定位。分支共享绑定，部署和排期各自推进。
#[derive(Default)]
pub(super) struct AxisNames<'a> {
    declarations: HashMap<Declaration<'a>, EventNameId>,
    axes: HashMap<Declaration<'a>, Arc<axis::NamedAxis>>,
    pub(super) opening: Option<EventNameId>,
    pub(super) opening_event: Option<u32>,
}

impl<'a> AxisNames<'a> {
    /// 具名轴的公开名称、可见性和战斗事件编号随场景固定。
    pub(super) fn new(rules: &'a Mechanics, names: &mut EventNames<'a>) -> Self {
        let mut result = Self::default();
        for name in rules
            .scheduled_events
            .iter()
            .map(|e| e.id.as_str())
            .chain(rules.starskiff.iter().map(|e| e.id.as_str()))
            .chain(rules.aha_moment.iter().map(|_| MOMENT_NAME))
            .chain(rules.traditional_summons.iter().map(|s| s.id.as_str()))
            .chain(rules.shared_phases.keys().map(String::as_str))
            .chain(std::iter::once(COUNTDOWN_NAME))
        {
            let key = names.bind(name);
            result.declarations.insert(Declaration(name), key);
            result.axes.insert(
                Declaration(name),
                Arc::new(axis::NamedAxis::new(name, key, rules)),
            );
        }
        for summon in &rules.traditional_summons {
            result.bind(names, &summon.action.id);
        }
        for (_, trigger) in rules.ordered_triggers() {
            if let Some(EventId::Axis(name)) = &trigger.subject {
                result.bind(names, name);
            }
        }
        if let Some(event) = &rules.opening_battle_event {
            result.opening = Some(names.bind(&event.id));
            result.opening_event = rules.battle_event_ids.get(&event.id).copied();
        }
        result
    }

    pub(super) fn bind(&mut self, names: &mut EventNames<'a>, name: &'a str) {
        self.declarations
            .insert(Declaration(name), names.bind(name));
    }

    /// 仅接收本场声明。名称相同的不同声明共用编号。
    pub(super) fn known(&self, name: &str) -> EventNameId {
        self.declarations[&Declaration(name)]
    }

    pub(super) fn axis(&self, name: &str) -> Arc<axis::NamedAxis> {
        self.axes[&Declaration(name)].clone()
    }
}

#[derive(Clone, Copy)]
pub(super) struct IndependentId(usize, bool);
impl IndependentId {
    pub(super) fn is_enemy(self) -> bool {
        self.1
    }

    fn axis(self, name: &str, names: &AxisNames<'_>, speed: f64) -> Axis {
        Axis::named_axis(name, names, speed, AxisKind::Independent(self))
    }
}

/// 独立实体拥有自己的机制状态，由轴位或战斗事件驱动。
///
/// 星槎和阿哈时刻到点执行自身行为。复活倒计时响应死亡，使用现有轮次轴。
/// 独立实体的事件入口由此模块分派，普通单位与传统召唤物的配置监听使用 [Trigger]。
#[derive(Clone)]
pub(super) enum IndependentAction {
    Starskiff(StarskiffState),
    Moment,
    Scheduled(usize, bool, Option<UnitId>),
    SharedPhase(usize, bool),
    RevivalCountdown(currency_wars::revival::RevivalCountdown),
}

#[derive(Clone, Default)]
pub(super) struct Independents<'a> {
    entries: Vec<IndependentAction>,
    /// 开场监听可以改写排期。轴位在召唤物和其他独立实体之后加入时间线，保留同刻顺序。
    opening_axes: Vec<Axis>,
    phases: Vec<phase::Phase<'a>>,
    /// 轴位只追加，额外时刻和常规时刻共用登记时的槽位。
    pub(super) moment_axis: Option<usize>,
    pub(super) moment_speed: f64,
    pub(super) performers: Vec<UnitId>,
    pub(super) requested_elation: std::collections::VecDeque<elation::RequestedElation>,
    /// 前置欢愉技已经施放，结清场上变化后继续本次联动的压轴。
    pub(super) paused_finale: Option<elation::RequestedElation>,
    pub(super) active_elation: Option<elation::RequestedElation>,
    pub(super) moment_damage: Option<f64>,
    pub(super) paused_moment: Option<elation::PausedMoment>,
    pub(super) extra_moments: std::collections::VecDeque<f64>,
    pub(super) extra_points: Option<f64>,
}

impl Independents<'_> {
    pub(super) fn capacity_for(input: &Scenario) -> usize {
        input.mechanics.scheduled_events.len()
            + input.mechanics.shared_phases.len()
            + usize::from(input.mechanics.starskiff.is_some())
            + usize::from(input.mechanics.aha_moment.is_some())
    }

    pub(super) fn register(&mut self, action: IndependentAction) -> IndependentId {
        let id = IndependentId(
            self.entries.len(),
            matches!(
                action,
                IndependentAction::SharedPhase(_, true) | IndependentAction::Scheduled(_, true, _)
            ),
        );
        self.entries.push(action);
        id
    }

    pub(super) fn get(&self, id: IndependentId) -> &IndependentAction {
        &self.entries[id.0]
    }

    pub(super) fn get_mut(&mut self, id: IndependentId) -> &mut IndependentAction {
        &mut self.entries[id.0]
    }
}

impl<'a, F: DamageFormula> State<'a, F> {
    /// 在开场扣血等效果派发事件前，登记可排期的独立事件。
    pub(super) fn prepare_scheduled_events(&mut self) -> Result<(), String> {
        for (i, e) in self.rules().scheduled_events.iter().enumerate() {
            if e.id.is_empty()
                || e.speed <= 0.
                || !e.speed.is_finite()
                || !(DISTANCE / e.speed).is_finite()
            {
                return Err(format!("invalid independent event {}", e.id));
            }
            let action = IndependentAction::Scheduled(i, e.enemy, None);
            let id = self.independents.register(action);
            let axis = id
                .axis(&e.id, &self.axis_names, e.speed)
                .initially_dormant(true);
            self.independents.opening_axes.push(axis);
        }
        Ok(())
    }

    pub(super) fn spawn_independents(&mut self) -> Result<(), String> {
        self.spawn_starskiff()?;
        self.spawn_moment()?;
        self.spawn_phases()?;
        for axis in std::mem::take(&mut self.independents.opening_axes) {
            if self.axes.iter().any(|a| a.name() == axis.name()) {
                let EventId::Axis(name) = axis.id() else {
                    unreachable!("scheduled events have named axes")
                };
                return Err(format!("invalid independent event {name}"));
            }
            self.append_axis(axis);
        }
        Ok(())
    }

    pub(super) fn register_independent(
        &mut self,
        name: &'a str,
        speed: f64,
        action: IndependentAction,
    ) -> (IndependentId, usize) {
        let id = self.independents.register(action);
        (id, self.append_axis(id.axis(name, &self.axis_names, speed)))
    }

    pub(super) fn begin_independent_action(&mut self, name: &'a str) -> Result<(), String> {
        self.record_resolution(None, name)?;
        self.actions += 1;
        Ok(())
    }

    /// 自带动作名的独立轴没有角色付款和选招，执行成功后才发布结束。
    /// 阿哈时刻仅共用排期计数，各参演者用自己的角色施放边界。
    pub(super) fn run_axis_action(
        &mut self,
        axis: usize,
        name: &'a str,
        apply: impl FnOnce(&mut Self, Source, EffectOrigin<'a>) -> Result<(), String>,
    ) -> Result<(), String> {
        self.begin_independent_action(name)?;
        let source = Source::Axis(axis);
        let action = name.into();
        self.open_action_events(source, action, |_, _| Ok(()))?;
        apply(self, source, action)?;
        self.close_action_events(source, action)
    }

    /// 原声明定位事件，开场暂存和正式登记共用排期校验。
    pub(super) fn schedule_event(
        &mut self,
        actor: UnitId,
        name: &str,
        delay: Option<f64>,
    ) -> Result<(), String> {
        let key = self.axis_names.known(name);
        let axis = self
            .axes
            .iter_mut()
            .chain(&mut self.independents.opening_axes)
            .find(|a| a.name() == Some(key))
            .ok_or_else(|| format!("unknown event {name}"))?;
        let AxisKind::Independent(id) = axis.kind() else {
            return Err("expected independent axis".into());
        };
        let IndependentAction::Scheduled(_, _, source) = &mut self.independents.entries[id.0]
        else {
            return Err("expected scheduled event".into());
        };
        axis.schedule_event(delay)?;
        *source = delay.map(|_| actor);
        Ok(())
    }
    pub(super) fn act_independent(
        &mut self,
        turn: timeline::IndependentTurn,
    ) -> Result<(), String> {
        use timeline::IndependentStep;
        let Some(step) = self.resume_independent(turn)? else {
            return Ok(());
        };
        match step {
            IndependentStep::Starskiff(id) => {
                self.act_starskiff(id, turn.axis())?;
                self.finish_independent_turn(turn)
            }
            IndependentStep::PhaseExpired(i) => self.expire_phase(i),
            IndependentStep::Scheduled(index, actor) => {
                let event = &self.rules().scheduled_events[index];
                self.run_axis_action(turn.axis(), &event.id, |state, _, action| {
                    state.apply_effects(actor, action, &event.effects)
                })
            }
            IndependentStep::Moment => self.act_moment(turn),
        }
    }
}
