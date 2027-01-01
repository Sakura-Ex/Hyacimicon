//! 给整局策略的只读输入。候选使用界面下标，角色、装备与效果使用局内编号。
//! 取样和结算由 [RunSession] 负责，策略只需持有 [Observation]。
mod board;
mod menu;
mod shop;
mod traits;

pub use board::{Board, BoxContents, Card, Character, EquipmentView, Inventory, Reforge, Reserve};
pub use menu::{Menu, Supply};
pub use shop::{Goods, Shop, TrainShop};
pub use traits::{Garden, Synergy, Traits};

use super::{EnemyPreview, LegalActions, RunAccount, RunSession};
use crate::{
    CharacterId, Health, UnitId,
    companion::{Companion, Contract, TeaOption, Treasury},
    effect::{EffectHandle, EffectStatus, MemberTarget},
    environment::{DisabledAffix, EnvironmentId, Peppy},
    opponents::Rival,
    route::{InvestmentId, NodeFury, NodeId, NodeKind, session::MatchSession},
    shop::DifficultyStage,
    spotlight::SpotlightOption,
};

/// 一个决策点的可见信息和操作。保存后可独立于原局面读取。
#[derive(Clone, Debug, PartialEq)]
pub struct Observation {
    /// 本局已确认的账号进度，生成首屏时冻结。
    pub account: RunAccount,
    /// 本次选中的大难度与小难度进度。
    pub difficulty: DifficultyStage,
    /// 开局已揭晓的奇遇伙伴和当前变体。
    pub companion: Companion,
    /// 按第一至第三位面排列的竞争对手与敌方候选。
    pub rivals: [Rival; 3],
    /// 开局公布的词缀，保留原顺序。当前还生效的词缀见 [Run::affixes]。
    pub opening_affixes: Vec<u32>,
    /// 该步骤已显示的菜单。可提交的操作及当前凭证见 [`Self::actions`]。
    pub menu: Menu,
    /// 遭遇二选一按左右顺序提供名单，含额外扑满的出场编号。
    pub enemies: Option<EnemyPreview>,
    /// 选择投资环境后建立运营局面。
    pub run: Option<Run>,
    /// 与这份观察同时签发。一次提交成功后应重新读取。
    pub actions: LegalActions,
}

/// 标准博弈的整局战果。单场战斗的胜负由战斗结算提供。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunOutcome {
    /// 末关结算完成，小队还有生命。
    Cleared,
    /// 小队结算后生命归零。
    Defeated,
}

impl Observation {
    /// 只有整局结束才返回战果。末关计时结束时，剩余生命决定是否通关。
    ///
    /// ```
    /// use run_core::simulation::RunSession;
    /// let game = RunSession::new(42);
    /// assert_eq!(game.observe().outcome(), None);
    /// ```
    pub fn outcome(&self) -> Option<RunOutcome> {
        if !matches!(self.menu, Menu::Finished) {
            return None;
        }
        Some(if self.run.as_ref()?.health.current > 0 {
            RunOutcome::Cleared
        } else {
            RunOutcome::Defeated
        })
    }
}

impl RunSession {
    /// 读取本步的策略输入。重复读取保留同一操作凭证、候选和随机进度。
    ///
    /// ```
    /// use run_core::simulation::{RunSession, observation::Menu};
    /// let mut game = RunSession::new(42);
    /// let before = game.observe();
    /// assert!(matches!(before.menu, Menu::Environments { .. }));
    /// assert_eq!(before, game.observe());
    /// game.submit(before.actions.step, before.actions.operations[0].clone()).unwrap();
    /// assert!(game.observe().run.is_some());
    /// assert!(before.run.is_none());
    /// ```
    pub fn observe(&self) -> Observation {
        let menu = self.decision().1.into();
        let run = self.game().map(|game| Run::visible(game, &menu));
        Observation {
            account: self.account(),
            difficulty: self.difficulty_stage(),
            companion: self.companion(),
            rivals: *self.rivals(),
            opening_affixes: self.opening_affixes().to_vec(),
            menu,
            enemies: self.enemy_preview(),
            run,
            actions: self.legal_actions(),
        }
    }
}

/// 当前持有的光环。同名角色的多枚光环分别列出，按状态区分覆盖和到期。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spotlight {
    /// 该枚光环对应的效果登记编号，用于选择具体的重选对象。
    pub handle: EffectHandle,
    /// 这条记录所属的位面。
    pub plane: u8,
    /// 当前绑定的成员范围。绑定角色定义时由本次上阵实例继承。
    pub target: MemberTarget,
    /// 已确认的光环定义与选择参数。
    pub selected: SpotlightOption,
    /// 该来源当前是否生效、暂停、被覆盖或到期。
    pub status: EffectStatus,
    /// 从师已选的角色定义，是否实际生效另查角色牌的师父实例。
    pub mentor: Option<CharacterId>,
    /// 依该枚光环规则解释的层数或倒计时。
    pub progress: u8,
    /// 进阶刷新已经积累的层数。
    pub refresh_stacks: u16,
}

/// 已经确定的运营资源、进度和当前节点。
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    /// 当前实际位置。位面和位面内序号均从 1 开始。
    pub node: NodeId,
    /// 应用路线替换后当前节点的玩法。
    pub kind: NodeKind,
    /// 当前节点的状态。临时补给沿用首领的位置，补给期间为普通。
    pub fury: NodeFury,
    /// 本位面已公开的全部狂化、弱化节点，按地图顺序排列。
    pub plane_fury: Vec<(NodeId, NodeFury)>,
    /// 从开局起累计的正式入场次数，跳过补给。
    pub entered_nodes: usize,
    /// 小队当前生命与有效上限。
    pub health: Health,
    /// 战后恢复仍无法存活时是否可使用保险。
    pub insurance_available: bool,
    /// 首次低于理赔生命门槛的奖励是否已发放。
    pub claims_paid: bool,
    /// 截至本次观察的累计实际生命损失。
    pub cumulative_health_loss: u32,
    /// 当前可用金币，未含待结算的节点收益。
    pub coins: u32,
    /// 以当前余额开战时可得的利息金币。
    pub interest: u32,
    /// 当前规则允许的最高利息金币。
    pub interest_cap: u32,
    /// 上次节点结算后的连胜场数。
    pub win_streak: u32,
    /// 当前等待完胜才可发放的战后香槟金币。
    pub pending_champagne_gold: u32,
    /// 遭遇待选时为分支加成前的难度，开战和暂离时沿用签发值。
    pub enemy_difficulty: u64,
    /// 当前节点的削弱与替换概率，实际替换由战斗驱动判定。
    pub silver_wolf: crate::route::session::SilverWolfEffects,
    /// 当前仍生效的敌人词缀编号，按原次序排列。
    pub affixes: Vec<u32>,
    /// 已被吸星魔王吸收的词缀编号。
    pub absorbed: Vec<u32>,
    /// 环境 146 禁用的词缀编号和原展示位置。
    pub disabled: Option<DisabledAffix>,
    /// 已持有的角色、位置、特殊单位和上阵限制。
    pub board: Board,
    /// 当前装备、道具、未开晶矿及已展开的重铸候选。
    pub inventory: Inventory,
    /// 商店等级、交易价格和已经展示的各类货架。
    pub shop: Shop,
    /// 当前羁绊、指定目标与角色成长进度。
    pub traits: Traits,
    /// 在初始菜单中确认的环境，选择蓝海时保留蓝海编号。
    pub selected_environment: Option<EnvironmentId>,
    /// 本局实际生效的环境，蓝海揭晓后指向目标环境。
    pub environment: Option<EnvironmentId>,
    /// 当前轮换环境选中的一至五费档，未来入场结果留在会话中。
    pub rotation_cost: Option<u8>,
    /// 命运礼物距离发放还需等待的步数。
    pub gift_wait: Option<u8>,
    /// 英雄登场受限实例及剩余等待步数，实例离局后解除限制。
    pub hero_wait: Option<(UnitId, u8)>,
    /// 佩佩目前佩戴和已转移的星徽记录。
    pub peppy: Option<Peppy>,
    /// 环境 106 或 120 到一次性奖励还需的刷新次数，已领取为零，其他环境为 `None`。
    pub refreshes_until_reward: Option<u8>,
    /// 截至当前已经持有的投资编号，按取得顺序排列。
    pub investments: Vec<InvestmentId>,
    /// 伙伴在本位面提供的首次投资刷新升档是否仍可用。
    pub investment_refresh_upgrade: bool,
    /// 人脉进阶的当前非独立羁绊数和下次领奖门槛。
    pub network_progress: Option<(u16, u32)>,
    /// 仍持有的各枚主角光环，含同一角色上暂时被覆盖的记录。
    pub spotlights: Vec<Spotlight>,
    /// 已解锁的常规光环空位数，补位还需消耗重选机会。
    pub spotlight_vacancies: u8,
    /// 尚可免费重抽光环候选的次数。
    pub free_spotlight_refreshes: u32,
    /// 已取得的额外光环重选次数。
    pub extra_spotlight_changes: u32,
    /// 当前茶歇可确认的选项，无待领取茶歇时为空。
    pub tea: Vec<TeaOption>,
    /// 已确认的伙伴茶歇事件所用的效果编号。
    pub chosen_tea_event: Option<crate::companion::CompanionEffectId>,
    /// 本次菇菇兔变身揭晓的伙伴效果。
    pub tea_mimic: Option<crate::companion::CompanionEffectId>,
    /// 奇遇伙伴当前可领取的宝库，仅展示晶矿品质。
    pub treasury: Option<Treasury>,
    /// 当前已接取的不死狼委托及达标进度。
    pub contract: Option<Contract>,
    /// 人才黑洞当前标记的零基商店货位。
    pub black_hole_slot: Option<usize>,
    /// 黑洞乱流标记的零基备战席位置，下次正式入场时检查该格。
    pub turbulent_bench: Option<usize>,
    /// 当前持有的坍缩奇点实例及增幅，包括暂未穿戴的情况。
    pub singularity: Option<crate::companion::Singularity>,
}

impl Run {
    fn visible(game: &MatchSession, menu: &Menu) -> Self {
        let route = game.route();
        let node = route.current();
        let run = game.run();
        let environment = run.environment();
        Self {
            node: node.key,
            kind: node.kind,
            fury: node.fury,
            plane_fury: route.plane_fury().collect(),
            entered_nodes: route.entered_nodes(),
            health: run.health(),
            insurance_available: run.insurance_available(),
            claims_paid: run.claims_paid,
            cumulative_health_loss: run.cumulative_health_loss,
            coins: run.economy.coins(),
            interest: run.effects.interest_for(run.economy.coins()),
            interest_cap: run.effects.interest_cap(),
            win_streak: run.win_streak(),
            pending_champagne_gold: run.pending_champagne_gold(),
            enemy_difficulty: game.visible_enemy_difficulty(),
            silver_wolf: crate::route::session::SilverWolfEffects::at(run, node),
            affixes: run.enemy_affixes().unwrap_or_default().to_vec(),
            absorbed: environment
                .map(|env| env.absorbed_enemy_affixes())
                .unwrap_or_default()
                .to_vec(),
            disabled: environment.and_then(|env| env.disabled_enemy_affix()),
            board: Board::from(run),
            inventory: Inventory::from(run),
            shop: Shop::from(run),
            traits: Traits::visible(run, menu),
            selected_environment: environment.map(|env| env.selected),
            environment: environment.map(|env| env.id),
            rotation_cost: environment.and_then(|env| env.rotation_cost()),
            gift_wait: environment.and_then(|env| env.gift_wait()),
            hero_wait: run.hero_wait(),
            peppy: run.peppy(),
            refreshes_until_reward: run.effects.refreshes_until_reward(),
            investments: run.investments().to_vec(),
            network_progress: run.network_progress(),
            spotlights: run
                .spotlights
                .owned()
                .map(|record| Spotlight {
                    handle: record.handle,
                    plane: record.plane,
                    target: record.target,
                    selected: record.selected,
                    status: run.effects.status(record.handle).expect("owned spotlight"),
                    mentor: record.mentor,
                    progress: record.progress,
                    refresh_stacks: record.refresh_stacks,
                })
                .collect(),
            spotlight_vacancies: run.spotlights.vacancies(),
            free_spotlight_refreshes: run.spotlights.free_refreshes(),
            extra_spotlight_changes: run.spotlights.extra_changes(),
            tea: if route.tea_due() {
                run.tea_options()
            } else {
                Vec::new()
            },
            chosen_tea_event: run.companion.chosen_tea_event(),
            tea_mimic: run.companion.tea_mimic(),
            investment_refresh_upgrade: run.companion.investment_refresh_upgrade(),
            treasury: run.companion.treasury(),
            contract: run.companion.contract(),
            black_hole_slot: run.companion.black_hole_slot(),
            turbulent_bench: run.companion.turbulent_bench(),
            singularity: run.singularity(),
        }
    }
}
