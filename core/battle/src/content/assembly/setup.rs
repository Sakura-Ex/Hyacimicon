use super::*;
use crate::elements::ElementProfile;
use crate::modifiers::ModifierDefinition;
use crate::variables::{VariableId, VariableRegistrar};

mod common;
mod destruction;
mod elation;
mod erudition;
mod links;
mod nihility;
mod preservation;
mod remembrance;
pub(crate) use links::TeamLinkSetup;

/// 按入场顺序返回实际参战的实例与玩法面板，跳过仅计入羁绊的队员。
pub(super) fn participant_panels_mut<'a>(
    allies: &'a [Unit],
    mechanics: &'a mut Mechanics,
) -> impl Iterator<Item = (UnitId, &'a mut CurrencyWarsPanel)> {
    let roster_only = &mechanics.roster_only;
    allies
        .iter()
        .zip(&mut mechanics.currency_wars)
        .enumerate()
        .filter(move |(index, _)| !roster_only.contains(index))
        .map(|(_, (unit, panel))| (unit.id, panel))
}

pub(super) type TeamLink = fn(&mut TeamLinkSetup<'_>) -> Result<(), String>;
/// 装备安装后执行的角色回调，参数依次为持有者的组装接口、养成和本场队伍。
pub(crate) type CharacterLink =
    fn(&mut CharacterSetup<'_>, &CharacterBuild, &Team) -> Result<(), String>;

#[derive(Default)]
pub(super) struct AfterInstall {
    pub links: Vec<TeamLink>,
    pub character_links: Vec<(UnitId, CharacterLink)>,
    speed_snapshots: Vec<(usize, Trigger)>,
    binding_error: Option<String>,
}

impl AfterInstall {
    pub(super) fn after_speed_aura(&mut self, position: usize) {
        for (at, _) in &mut self.speed_snapshots {
            *at = position;
        }
    }

    /// 快照保留原登记位置，只跨过同一事件里后来注册的队伍加速。
    pub(super) fn finish_listeners(&mut self, triggers: &mut Vec<Trigger>) -> Result<(), String> {
        if let Some(error) = self.binding_error.take() {
            return Err(error);
        }
        self.speed_snapshots.sort_by_key(|(at, _)| *at);
        for (at, snapshot) in self.speed_snapshots.drain(..).rev() {
            triggers.insert(at, snapshot);
        }
        Ok(())
    }
}

/// 装队端绑定唯一的参战实例。角色只能为该实例登记动作、资源和监听。
pub(crate) struct CharacterSetup<'a> {
    index: usize,
    entities: &'a super::identity::Entities,
    pub(super) allies: &'a mut [Unit],
    pub(super) mechanics: &'a mut Mechanics,
    pub(super) waves: &'a [Vec<Unit>],
    skill_point_maximum: u8,
    pub(super) moment: &'a mut Option<AhaMoment>,
    after_install: &'a mut AfterInstall,
}

impl Scenario {
    pub(super) fn character_setup<'a>(
        &'a mut self,
        index: usize,
        entities: &'a super::identity::Entities,
        moment: &'a mut Option<AhaMoment>,
        after_install: &'a mut AfterInstall,
    ) -> CharacterSetup<'a> {
        CharacterSetup {
            index,
            entities,
            allies: &mut self.allies,
            mechanics: &mut self.mechanics,
            waves: &self.waves,
            skill_point_maximum: self.ally_skill_points.maximum,
            moment,
            after_install,
        }
    }
}

/// 将宏声明的变量登记到当前参战实例，与显式变量共用槽位。
impl VariableRegistrar for CharacterSetup<'_> {
    fn variable(&mut self, name: &str, initial: f64) -> Result<VariableId, String> {
        UnitSetup::new(
            UnitSource::Character,
            &self.allies[self.index],
            self.mechanics,
            self.after_install,
        )
        .variable(name, initial)
    }
}

impl CharacterSetup<'_> {
    /// 所有角色完成技能和召唤物登记后，按注册顺序绑定队友效果。
    pub(crate) fn after_install(&mut self, link: TeamLink) {
        self.after_install.links.push(link);
    }

    /// 全队光锥与遗器安装完毕后，用当前队员的组装接口执行一次回调。回调失败时整队回滚。
    pub(crate) fn after_equipment(&mut self, link: CharacterLink) {
        let owner = self.owner();
        self.after_install.character_links.push((owner, link));
    }

    pub(crate) fn index(&self) -> usize {
        self.index
    }

    pub(crate) fn owner(&self) -> UnitId {
        self.unit().id
    }

    pub(crate) fn unit(&self) -> &Unit {
        &self.allies[self.index]
    }

    /// 读取持有者的基础攻击力。场景未拆分白值时使用初始面板攻击力。
    pub(crate) fn owner_base_attack(&self) -> f64 {
        self.mechanics
            .base_attack
            .get(&self.owner())
            .copied()
            .unwrap_or(self.unit().stats.attack)
    }

    pub(crate) fn allies(&self) -> &[Unit] {
        self.allies
    }

    pub(crate) fn row(&self) -> BattleRow {
        self.mechanics.ally_row(self.index)
    }

    pub(crate) fn ally_row(&self, index: usize) -> BattleRow {
        self.mechanics.ally_row(index)
    }

    /// 取得最终排内的零基站位。未显式排阵时沿用战斗初始化的同排顺序。
    pub(crate) fn line_slot(&self, index: usize) -> Option<usize> {
        let row = self.line_row(index)?;
        match self.mechanics.ally_positions.get(index) {
            Some(crate::content::prelude::BattlePosition::Line { slot, .. }) => Some(*slot),
            _ => Some(
                (0..index)
                    .filter(|&i| self.line_row(i) == Some(row))
                    .count(),
            ),
        }
    }

    pub(crate) fn line_row(&self, index: usize) -> Option<BattleRow> {
        self.mechanics.line_row(index)
    }

    /// 读取本场队员的货币战争面板。普通战斗或未登记面板的实例返回空值。
    pub(crate) fn participant_panel(&self, id: UnitId) -> Option<&CurrencyWarsPanel> {
        self.mechanics.currency_wars.get(id.index())
    }

    pub(crate) fn panel(&self) -> Option<&CurrencyWarsPanel> {
        self.mechanics.currency_wars.get(self.index)
    }

    pub(crate) fn element_profile(&self, id: UnitId) -> Option<&ElementProfile> {
        self.mechanics.element_profiles.get(&id)
    }

    pub(crate) fn prepare_element(&mut self, element: crate::elements::Element) {
        self.mechanics
            .prepare_element(self.allies[self.index].id, self.waves, element);
    }

    pub(crate) fn trait_status(&self) -> &[LineupTrait] {
        &self.mechanics.trait_status
    }

    pub(crate) fn participants(&self) -> impl Iterator<Item = (usize, &Unit)> {
        self.mechanics.participants(self.allies)
    }

    pub(crate) fn max_wave_size(&self) -> usize {
        self.waves.iter().map(Vec::len).max().unwrap_or(0)
    }

    pub(crate) fn set_actions(&mut self, actions: Vec<Action>) {
        self.allies[self.index].actions = actions;
    }

    pub(crate) fn add_action(&mut self, action: Action) {
        self.allies[self.index].actions.push(action);
    }

    /// 登记可由效果控制出场与退场的召唤物。active 指定其初始在场状态。
    pub(crate) fn add_controlled_summon(
        &mut self,
        summon: TraditionalSummon,
        active: bool,
    ) -> Result<(), String> {
        let id = summon.id.clone();
        self.add_summon(summon)?;
        self.mechanics.controlled_summons.insert(id, active);
        Ok(())
    }

    /// 登记到当前角色，保留原事件主体。归属冲突由装队事务统一报告并回滚。
    fn bind_trigger(&mut self, trigger: Trigger) -> Option<Trigger> {
        let owner = self.owner();
        if trigger.owner != owner.into() {
            self.after_install.binding_error.get_or_insert_with(|| {
                format!(
                    "trigger owner {:?} does not match character {owner:?}",
                    trigger.owner
                )
            });
            return None;
        }
        Some(trigger)
    }

    /// 本人与响应分开传入，避免误将其他队员的持续监听绑定到当前角色。
    pub(crate) fn add_persistent_listener(
        &mut self,
        condition: crate::content::prelude::Condition,
        response: crate::content::prelude::PersistentResponse,
    ) {
        let owner = self.owner();
        self.mechanics
            .persistent_listeners
            .push(crate::content::prelude::PersistentListener {
                owner,
                condition,
                response,
            });
    }

    /// 同一角色的开场增益、伤害和插入申请可以分别登记，按各自的开场档位执行。
    pub(crate) fn add_opening(&mut self, at: priority::EnterBattle, effects: Vec<Effect>) {
        if !effects.is_empty() {
            self.add_trigger_at(
                at as i32,
                Trigger::new(self.owner(), BattleEvent::BattleStart, effects),
            );
        }
    }

    /// 每波沿用开场档位。后续波次在新敌人入场后执行，平级按站位登记顺序。
    /// 首波同时派发 BattleStart 和 WaveStart，后者跳过首波以免重复施放。
    pub(crate) fn add_wave_opening(&mut self, at: priority::EnterBattle, effects: Vec<Effect>) {
        self.add_opening(at, effects.clone());
        self.add_trigger_at(
            at as i32,
            Trigger::new(
                self.owner(),
                BattleEvent::WaveStart,
                vec![Effect::Conditional {
                    condition: Condition::AfterFirstWave,
                    then_effects: effects,
                    else_effects: vec![],
                }],
            ),
        );
    }

    pub(crate) fn add_trigger(&mut self, trigger: Trigger) {
        self.add_trigger_at(0, trigger);
    }

    /// 先校验监听归属，再在该事件内指定次序。平级沿用装队顺序。
    pub(crate) fn add_trigger_at(&mut self, priority: i32, trigger: Trigger) {
        let Some(trigger) = self.bind_trigger(trigger) else {
            return;
        };
        self.mechanics.register_trigger_at(priority, trigger);
    }

    /// 指定本人一项插入能力的优先级。普通行动和自动选招不读取该值。
    pub(crate) fn set_insert_ability_priority(
        &mut self,
        action: &str,
        priority: InsertAbilityPriority,
    ) -> &mut InsertAbilityRule {
        self.mechanics
            .set_insert_ability_priority(self.allies[self.index].id, action, priority)
    }

    /// 指定本人已有动作的插入顺序。重新选招的回合在请求中声明顺序。
    pub(crate) fn set_insert_action_priority(
        &mut self,
        kind: RequestKind,
        action: &str,
        priority: InsertActionPriority,
    ) {
        self.mechanics.set_insert_action_priority(
            self.allies[self.index].id,
            kind,
            action,
            priority,
        );
    }

    /// 复活时将快照排在队伍加速之后。开场由 EnterBattle 各档决定顺序。
    pub(crate) fn add_speed_aura(&mut self, trigger: Trigger) {
        debug_assert_eq!(trigger.event, BattleEvent::Revive);
        self.add_trigger(trigger);
        self.after_install
            .after_speed_aura(self.mechanics.triggers.len());
    }

    pub(crate) fn add_speed_snapshot(&mut self, trigger: Trigger) {
        debug_assert_eq!(trigger.event, BattleEvent::Revive);
        let Some(trigger) = self.bind_trigger(trigger) else {
            return;
        };
        self.after_install
            .speed_snapshots
            .push((self.mechanics.triggers.len(), trigger));
    }

    pub(crate) fn add_triggers(&mut self, triggers: impl IntoIterator<Item = Trigger>) {
        for trigger in triggers {
            self.add_trigger(trigger);
        }
    }

    pub(crate) fn register_modifier<'a>(
        &mut self,
        id: &'a str,
        definition: ModifierDefinition,
        status: Option<StatusRule>,
    ) -> Result<(), &'a str> {
        self.mechanics.register_modifier(id, definition, status)
    }

    /// 为已登记的角色状态追加单位事件响应。用 `ModifierKey::name()` 传入定义名。
    /// 事件主体须直接持有该状态，效果以状态原施加者的身份执行。
    /// 状态未定义或事件为全局事件时返回错误，已有响应保持原顺序。
    pub(crate) fn add_modifier_trigger(
        &mut self,
        id: &str,
        trigger: ModifierTrigger,
    ) -> Result<(), String> {
        unit_setup::register_modifier_trigger(self.mechanics, id, trigger)
    }

    pub(crate) fn modifier_id_in_use(&self, id: &str) -> bool {
        self.mechanics.modifier_id_in_use(id)
    }

    pub(crate) fn value(&self, key: &str) -> Option<f64> {
        self.mechanics
            .dynamic_values
            .get(&self.owner())?
            .get(&key.into())
            .copied()
    }

    /// 只预留本地槽，不提前向初值或快照写零。首次赋值前用 read_or 读取。
    pub(crate) fn declare_variable(&mut self, key: VariableKey) -> Result<(), String> {
        let owner = self.owner();
        self.mechanics.register_variable_key(owner, key)
    }

    /// 登记当前持有者的私有变量和场景初值。同名变量或重复槽号会在写入前报错。
    pub(crate) fn set_variable(&mut self, key: VariableKey, value: f64) -> Result<(), String> {
        let owner = self.owner();
        if self.value(key.name()).is_some() {
            return Err(format!("duplicate variable {owner:?}/{}", key.name()));
        }
        self.mechanics.register_variable_key(owner, key)?;
        self.set_value(key.into(), value);
        Ok(())
    }

    pub(crate) fn set_value(&mut self, key: String, value: f64) -> Option<f64> {
        self.mechanics
            .dynamic_values
            .entry(self.allies[self.index].id)
            .or_default()
            .insert(key.into(), value)
    }

    /// 将指定招式留给插入请求，普通和额外回合的选招列表都排除该招式。
    pub(crate) fn request_only(&mut self, action: crate::content::prelude::ActionKey) {
        self.mechanics
            .request_only_actions
            .entry(self.allies[self.index].id)
            .or_default()
            .insert(action.into());
    }

    pub(crate) fn set_automatic(&mut self) {
        self.mechanics
            .automatic_allies
            .insert(self.allies[self.index].id);
    }

    pub(crate) fn set_panel_base(
        &mut self,
        front: Option<f64>,
        back: Option<f64>,
        correction: f64,
        per_eidolon: f64,
    ) -> Result<(), String> {
        self.mechanics
            .currency_wars
            .get_mut(self.index)
            .ok_or("missing currency wars panel")?
            .set_base(front, back, correction, per_eidolon);
        Ok(())
    }

    /// 前台增幅在本人的基础面板安装成功后叠加。
    pub(crate) fn add_front_strength(&mut self, bonus: f64) {
        self.mechanics.currency_wars[self.index].front.bonus += bonus;
    }

    pub(crate) fn add_back_strength(&mut self, bonus: f64) {
        self.mechanics.currency_wars[self.index].back.bonus += bonus;
    }

    pub(crate) fn sync_panel_row(&mut self) {
        let row = self.row();
        if let Some(panel) = self.mechanics.currency_wars.get_mut(self.index) {
            panel.row = row;
        }
    }

    /// 返回所有留场角色的容量加成生效后的战技点上限。
    pub(crate) fn skill_point_maximum(&self) -> u8 {
        self.skill_point_maximum
    }
}
