use crate::{
    CharacterId, RunState,
    traits::{Chimera, ChimeraId, MoonLordProgress, TraitId, TraitKind, TraitStatus, WishProgress},
};

/// 羁绊按定义表下标排列，保留尚未激活的羁绊，便于比较换人前后的门槛。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Synergy {
    /// 局内羁绊编号，可与角色定义和选路操作关联。
    pub id: TraitId,
    /// 对应的 S2 羁绊数据编号，未绑定时为 `None`。
    pub s2_id: Option<u32>,
    /// 此项羁绊的类别。
    pub kind: TraitKind,
    /// 按升序列出的各档人数门槛。
    pub thresholds: Box<[usize]>,
    /// 当前人数及实际生效档位。
    pub status: TraitStatus,
    /// 本局保留的指定角色定义，含因站位或档位暂时失效的选择。
    pub targets: Vec<CharacterId>,
    /// 满足当前使用条件的指定对象，无有效组合时为空。
    pub active_targets: Vec<CharacterId>,
}

/// 花园居民、尚未兑现的金币和已展示的招聘对象。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Garden {
    /// 已累积的花园能量。
    pub energy: u32,
    /// 待招聘次数，包含已展示但尚未领取的本轮。
    pub pending: u32,
    /// 当前在住的各只奇美拉及其星级。
    pub residents: Vec<Chimera>,
    /// 画饼王尚未兑现的各组剩余有效入场次数与到期金币。
    pub promises: Vec<(u16, u16)>,
    /// 当前居民与已展示招聘对象的局内编号和 S2 编号对应表，按种类去重。
    pub visible_ids: Vec<(ChimeraId, u32)>,
}

/// 羁绊和角色机制当前的累计值。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Traits {
    /// 按局内羁绊下标排列的计数、门槛和指定对象。
    pub synergies: Vec<Synergy>,
    /// 星核猎手剧本和饭店菜单的已揭晓结果与发放记录。
    pub equipment: Option<crate::items::TraitEquipment>,
    /// 幻乐之主能量、实际费用和上阵星数进度。
    pub moon_lord: Option<MoonLordProgress>,
    /// 千星商会档位、充能和宝库状态。
    pub chamber: crate::traits::Chamber,
    /// 开局选定的幻月分支及当前进度。
    pub moon_game: Option<crate::traits::MoonGame>,
    /// 已登记的愿力等级和本级点数。
    pub wish: Option<WishProgress>,
    /// 已通过献祭取得的永久薪火。
    pub phainon_flame: u32,
    /// 本次备战是否已用掉白厄献祭机会。
    pub phainon_sacrifice_used: bool,
    /// 当前阵容是否激活史瓦罗改装。
    pub svarog_active: bool,
    /// 史瓦罗改装生效期间累计的入场次数。
    pub svarog_entered_nodes: usize,
    /// 已结算的飞霄实际战勋，星级赠送另计。
    pub feixiao_merit: u32,
    /// 后台赛飞儿跨战保留的翻飞之币充能。
    pub cipher_coins: u32,
    /// 已结算的波提欧、巡猎三月七、海瑟音、那刻夏和绯英成长。
    pub growth: crate::route::session::CharacterGrowth,
    /// 饮月当前可选或改选的路径羁绊。
    pub imbibitor_options: Vec<TraitId>,
    /// 饮月当前实际贡献的路径，三星起可同时包含四项。
    pub imbibitor_traits: Vec<TraitId>,
    /// 银狼 LV.999 下一次需要选择改件的星级。
    pub pending_silver_wolf_star: Option<u8>,
    /// 已依次安装的控制台改件编号。
    pub silver_wolf_console: Vec<u32>,
    /// 史瓦罗尚未完成的改装次数。
    pub svarog_pending: usize,
    /// 已确认的史瓦罗改装编号，保留重复升级。
    pub svarog_enhancements: Vec<u32>,
    /// 已登记奇兽花园的居民、招聘进度和可见对象。
    pub garden: Option<Garden>,
}

impl Traits {
    pub(super) fn visible(run: &RunState, menu: &super::Menu) -> Self {
        let catalog = run.catalog();
        let synergies = (0..catalog.trait_count())
            .map(|index| {
                let id = TraitId::from_index(index);
                let def = catalog.trait_definition(id);
                Synergy {
                    id,
                    s2_id: def.s2_id,
                    kind: def.kind,
                    thresholds: def.thresholds.clone(),
                    status: run.traits.status(id),
                    targets: run.traits.targets(id).to_vec(),
                    active_targets: run.active_trait_targets(id).to_vec(),
                }
            })
            .collect();
        let garden = run.traits.garden().map(|g| {
            // 招聘可能已抽取，当前决策仍在处理改装或换位。
            let candidates = match menu {
                super::Menu::Chimeras(offer) => &offer.choices[..],
                _ => &[],
            };
            let mut visible_ids = Vec::new();
            for id in g
                .residents()
                .iter()
                .map(|c| c.id)
                .chain(candidates.iter().filter_map(|entry| entry.chimera()))
            {
                if let Some(number) = g.s2_id(id)
                    && !visible_ids.contains(&(id, number))
                {
                    visible_ids.push((id, number));
                }
            }
            Garden {
                energy: g.energy(),
                pending: g.pending(),
                residents: g.residents().to_vec(),
                promises: g.promised_gold().to_vec(),
                visible_ids,
            }
        });
        Self {
            synergies,
            equipment: run.trait_equipment(),
            garden,
            moon_lord: run.traits.moon_lord_progress(),
            chamber: run.chamber(),
            moon_game: run.moon_game(),
            wish: run.traits.wish_progress(),
            phainon_flame: run.traits.phainon_flame(),
            phainon_sacrifice_used: run.traits.phainon_sacrifice_used(),
            svarog_active: run.traits.svarog_progress().active,
            svarog_entered_nodes: run.traits.svarog_progress().entered_nodes,
            feixiao_merit: run.feixiao_merit(),
            cipher_coins: run.cipher_coins(),
            growth: run.battle_counters().growth,
            imbibitor_options: run.imbibitor_options().to_vec(),
            imbibitor_traits: run.imbibitor_traits().to_vec(),
            pending_silver_wolf_star: run.pending_silver_wolf_star(),
            silver_wolf_console: run.traits.silver_wolf_console().to_vec(),
            svarog_pending: run.traits.svarog_progress().pending,
            svarog_enhancements: run.traits.svarog_progress().enhancements.clone(),
        }
    }
}
