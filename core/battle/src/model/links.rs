//! 战斗联动的查询、局部更新与可重入事件。联动配置由建场方校验并登记。
use crate::{mechanics::attributes::Attribute, model::*, variables::ValueKey};
use std::any::Any;

/// 由开场监听向对应的主人发送，使用执行时的面板和能量。
#[derive(Clone, Copy, Debug)]
#[cfg_attr(
    feature = "diagnostics",
    derive(serde::Deserialize, serde::Serialize),
    serde(rename_all = "snake_case")
)]
pub enum LinkSignal {
    /// 根据开场时的能量结算回能。
    OpeningEnergy,
    /// 执行已登记的秘技。
    Technique,
}

/// 联动规则可读取的战况及可提交的操作。计时、伤害和行动轴始终由引擎维护。
pub trait Battle {
    fn links(&self) -> &Links;
    fn links_mut(&mut self) -> &mut Links;
    fn alive(&self, i: usize) -> bool;
    fn energy(&self, i: usize) -> (f64, f64);
    fn max_hp(&self, i: usize) -> f64;
    fn recharge(
        &mut self,
        actor: usize,
        to: usize,
        id: &str,
        amount: f64,
        fixed: bool,
    ) -> Result<(), String>;
    fn apply(
        &mut self,
        actor: usize,
        id: &str,
        target: Option<usize>,
        effect: Effect,
    ) -> Result<(), String>;
    fn first(&mut self, actor: usize, id: &str, target: Target) -> Result<Option<usize>, String>;
    fn summon(&mut self, owner: usize, id: &str) -> Result<(), String>;
    fn advance(&mut self, i: usize);
    fn invalidate_speed(&mut self, i: usize);
    fn refresh(&mut self, actors: &[usize]) -> Result<(), String>;
    /// 按装配时保存的键启动或重设主人的行动计时条。到期先执行效果，再派发到期事件。
    fn timer(
        &mut self,
        owner: usize,
        key: &ValueKey,
        speed: f64,
        expiry: Effect,
    ) -> Result<(), String>;
    /// 静默取消同一主人、同一键的行动计时条。
    fn cancel(&mut self, owner: usize, key: &ValueKey);
    fn current_source(&self, actor: usize) -> Option<usize>;
    fn form(&self, owner: usize) -> Option<&UltimateForm>;
    /// 用联动装配时保存的键读取指定实例的当前值，空槽返回 None。
    fn value(&self, i: usize, key: &ValueKey) -> Option<f64>;
    /// 清除指定实例的变量值，保留装配时登记的槽位。
    /// 清除普通标记。余额、绑定资源和活动计时条由各自的结算规则维护，误清时返回错误。
    fn clear(&mut self, i: usize, key: &ValueKey) -> Result<(), String>;
    fn applied(&self, actor: usize, to: usize, key: &str) -> bool;
    fn true_hit(
        &mut self,
        actor: usize,
        target: usize,
        action: &str,
        amount: f64,
    ) -> Result<(), String>;
    fn attacked(&self) -> &[usize];
    fn target(&self) -> Option<usize>;
}

/// 可引发嵌套结算的联动事件。
pub enum Event<'e> {
    Signal(usize, LinkSignal),
    Exit(usize),
    Cast(usize, &'e Action),
    GroupEnd(usize, &'e str),
    End(usize, &'e Action, bool),
}

/// 只读查询。加成累加，限制条件取交集，免疫取并集。
pub enum Query<'q> {
    Allows(usize, &'q str, &'q mut bool),
    Combo(usize, &'q mut f64),
    Project(usize, &'q dyn Fn(usize) -> bool, &'q mut UnitResult),
    Preferred(usize, &'q str, &'q mut Option<usize>),
    Auto(
        usize,
        &'q str,
        &'q dyn Fn(usize) -> (f64, f64),
        &'q mut bool,
    ),
    Immune(usize, StatusKind, &'q mut bool),
    Attribute {
        actor: usize,
        stat: Attribute,
        alive: &'q dyn Fn(usize) -> bool,
        base: &'q dyn Fn(usize) -> f64,
        speed: &'q dyn Fn(usize) -> f64,
        bonus: &'q mut f64,
    },
    Hit(
        usize,
        &'q str,
        &'q dyn Fn() -> f64,
        &'q mut f64,
        &'q mut Option<usize>,
    ),
}

/// 仅更新联动自身状态，不发起嵌套战斗结算。
pub enum Notice<'e> {
    Before(Option<usize>, bool),
    After,
    Attack(usize, &'e str, Option<usize>),
    Record(usize, usize, f64),
}

/// 事件入口只携带函数地址。执行期间可再次访问同一场战斗的联动状态。
pub type Dispatch = fn(&mut dyn Battle, Event<'_>) -> Result<(), String>;

/// 在新实例完成绑定后执行的入场操作，可安全访问刚更新的联动状态。
pub type OnEnter = fn(&mut dyn Battle, usize);

/// 一场战斗的联动注册表。只读查询和本地更新直接访问实例，战斗事件通过函数入口重入。
pub trait Registry: Send + Sync {
    /// 分支保留当前进度，之后各自更新。
    fn fork(&self) -> Box<dyn Registry>;
    /// 读取本注册表持有的运行状态。
    fn state(&self) -> &dyn Any;
    /// 修改本注册表持有的运行状态。
    fn state_mut(&mut self) -> &mut dyn Any;
    /// 汇总当前实例对查询的影响。
    fn query(&self, query: &mut Query<'_>);
    /// 记录无需调用战斗操作的状态变更。
    fn notify(&mut self, notice: Notice<'_>);
    /// 绑定新实例，按需返回绑定后的操作。
    fn enter(&mut self, owner: usize, actor: usize) -> Option<OnEnter>;
    /// 返回无状态的事件处理函数。
    fn dispatch(&self) -> Dispatch;
}

/// 当前会话的联动状态。没有登记时保留各查询的默认结果。
#[derive(Default)]
pub struct Links(Option<Box<dyn Registry>>);

impl Clone for Links {
    fn clone(&self) -> Self {
        Self(self.0.as_ref().map(|rules| rules.fork()))
    }
}

impl Links {
    /// 建场时接收已经核对过主人、动作与召唤模板的注册表。
    pub fn new(rules: impl Registry + 'static) -> Self {
        Self(Some(Box::new(rules)))
    }

    /// 没有联动时可跳过逐单位查询。
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_none()
    }

    /// 事件处理器按登记时的类型借用自身状态，下一次战斗操作前释放借用。
    pub fn state<T: Any>(&self) -> Result<&T, String> {
        self.0
            .as_ref()
            .and_then(|r| r.state().downcast_ref())
            .ok_or_else(|| "invalid link state".into())
    }

    /// 嵌套操作返回后重新借用，读取操作期间发生的退场、重召和层数变化。
    pub fn state_mut<T: Any>(&mut self) -> Result<&mut T, String> {
        self.0
            .as_mut()
            .and_then(|r| r.state_mut().downcast_mut())
            .ok_or_else(|| "invalid link state".into())
    }

    /// 先更新绑定，释放可变借用后再执行入场操作。
    pub(crate) fn enter(b: &mut dyn Battle, owner: usize, actor: usize) {
        let run = b.links_mut().0.as_mut().and_then(|r| r.enter(owner, actor));
        if let Some(run) = run {
            run(b, actor);
        }
    }

    /// 复制入口后释放注册表借用，嵌套事件会看到同一份最新状态。
    pub(crate) fn dispatch(b: &mut dyn Battle, event: Event<'_>) -> Result<(), String> {
        if let Some(run) = b.links().0.as_ref().map(|r| r.dispatch()) {
            return run(b, event);
        }
        if let Event::Signal(owner, _) = event {
            return Err(format!("missing link for {owner}"));
        }
        Ok(())
    }

    fn query(&self, mut query: Query<'_>) {
        if let Some(rules) = &self.0 {
            rules.query(&mut query);
        }
    }

    fn notify(&mut self, notice: Notice<'_>) {
        if let Some(rules) = &mut self.0 {
            rules.notify(notice);
        }
    }
}

impl Links {
    /// 合并各联动对当前动作的使用限制。
    pub(crate) fn allows(&self, i: usize, id: &str) -> bool {
        let mut v = true;
        self.query(Query::Allows(i, id, &mut v));
        v
    }
    /// 在行动开始前更新各联动的局部状态。
    pub(crate) fn before(&mut self, i: Option<usize>, ally: bool) {
        self.notify(Notice::Before(i, ally))
    }
    /// 清理本次行动的临时记录。
    pub(crate) fn after_action(&mut self) {
        self.notify(Notice::After)
    }
    /// 汇总联动额外提供的连击概率。
    pub(crate) fn combo_rate(&self, i: usize) -> f64 {
        let mut v = 0.;
        self.query(Query::Combo(i, &mut v));
        v
    }
    /// 将当前联动的可见状态写入对应单位的战斗结果。
    pub(crate) fn project(&self, i: usize, alive: impl Fn(usize) -> bool, out: &mut UnitResult) {
        self.query(Query::Project(i, &alive, out))
    }
    /// 返回动作优先选择的目标，由调用方核对目标是否合法。
    pub(crate) fn preferred(&self, i: usize, id: &str) -> Option<usize> {
        let mut v = None;
        self.query(Query::Preferred(i, id, &mut v));
        v
    }
    /// 按当前生命值和联动状态判断自动战斗是否可选该动作。
    pub(crate) fn auto(&self, i: usize, id: &str, hp: impl Fn(usize) -> (f64, f64)) -> bool {
        let mut v = true;
        self.query(Query::Auto(i, id, &hp, &mut v));
        v
    }
    /// 检查任一联动是否提供指定状态免疫。
    pub(crate) fn immune(&self, i: usize, kind: StatusKind) -> bool {
        let mut v = false;
        self.query(Query::Immune(i, kind, &mut v));
        v
    }
    /// 按当前存活状态、基础值与实时速度累计属性加成。
    pub(crate) fn attribute(
        &self,
        i: usize,
        stat: Attribute,
        alive: impl Fn(usize) -> bool,
        base: impl Fn(usize) -> f64,
        speed: impl Fn(usize) -> f64,
    ) -> f64 {
        let mut v = 0.;
        self.query(Query::Attribute {
            actor: i,
            stat,
            alive: &alive,
            base: &base,
            speed: &speed,
            bonus: &mut v,
        });
        v
    }
    /// 记录攻击开始时绑定的目标。
    pub(crate) fn attack_start(&mut self, i: usize, id: &str, target: Option<usize>) {
        self.notify(Notice::Attack(i, id, target))
    }
    /// 累加本次命中的增伤并返回需要记录伤害的联动下标。
    pub(crate) fn before_hit(
        &self,
        i: usize,
        id: &str,
        speed: impl Fn() -> f64,
        bonus: &mut f64,
    ) -> Option<usize> {
        let mut v = None;
        self.query(Query::Hit(i, id, &speed, bonus, &mut v));
        v
    }
    /// 按命中前返回的下标记录本次目标与伤害。
    pub(crate) fn record(&mut self, index: usize, target: usize, amount: f64) {
        self.notify(Notice::Record(index, target, amount))
    }
}
