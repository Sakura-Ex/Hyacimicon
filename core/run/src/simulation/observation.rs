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
    pub account: RunAccount,
    pub difficulty: DifficultyStage,
    pub companion: Companion,
    pub rivals: [Rival; 3],
    /// 开局公布的词缀，保留原顺序。当前还生效的词缀见 [Run::affixes]。
    pub opening_affixes: Vec<u32>,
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
    pub handle: EffectHandle,
    pub plane: u8,
    pub target: MemberTarget,
    pub selected: SpotlightOption,
    pub status: EffectStatus,
    pub mentor: Option<CharacterId>,
    pub progress: u8,
    pub refresh_stacks: u16,
}

/// 已经确定的运营资源、进度和当前节点。
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub node: NodeId,
    pub kind: NodeKind,
    /// 当前节点的状态。临时补给沿用首领的位置，补给期间为普通。
    pub fury: NodeFury,
    /// 本位面已公开的全部狂化、弱化节点，按地图顺序排列。
    pub plane_fury: Vec<(NodeId, NodeFury)>,
    pub entered_nodes: usize,
    pub health: Health,
    pub insurance_available: bool,
    pub claims_paid: bool,
    pub cumulative_health_loss: u32,
    pub coins: u32,
    pub interest: u32,
    pub interest_cap: u32,
    pub win_streak: u32,
    pub pending_champagne_gold: u32,
    /// 遭遇待选时为分支加成前的难度，开战和暂离时沿用签发值。
    pub enemy_difficulty: u64,
    /// 当前节点的削弱与替换概率，实际替换由战斗驱动判定。
    pub silver_wolf: crate::route::session::SilverWolfEffects,
    pub affixes: Vec<u32>,
    pub absorbed: Vec<u32>,
    pub disabled: Option<DisabledAffix>,
    pub board: Board,
    pub inventory: Inventory,
    pub shop: Shop,
    pub traits: Traits,
    pub selected_environment: Option<EnvironmentId>,
    pub environment: Option<EnvironmentId>,
    pub rotation_cost: Option<u8>,
    pub gift_wait: Option<u8>,
    pub hero_wait: Option<(UnitId, u8)>,
    pub peppy: Option<Peppy>,
    pub refreshes_until_reward: Option<u8>,
    pub investments: Vec<InvestmentId>,
    pub investment_refresh_upgrade: bool,
    pub network_progress: Option<(u16, u32)>,
    pub spotlights: Vec<Spotlight>,
    pub spotlight_vacancies: u8,
    pub free_spotlight_refreshes: u32,
    pub extra_spotlight_changes: u32,
    pub tea: Vec<TeaOption>,
    pub chosen_tea_event: Option<crate::companion::CompanionEffectId>,
    pub tea_mimic: Option<crate::companion::CompanionEffectId>,
    pub treasury: Option<Treasury>,
    pub contract: Option<Contract>,
    pub black_hole_slot: Option<usize>,
    pub turbulent_bench: Option<usize>,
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
