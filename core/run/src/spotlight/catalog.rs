//! GridFightSpotLight 4.8.0 dde48a738。难度取自图鉴 8f992be。
use super::{MemberBonuses, SpotlightOption, SpotlightRecord};

/// 主角光环图鉴编号。回放和诊断接口保留原数字。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpotlightId(pub(super) u32);

impl SpotlightId {
    /// 读取原始图鉴编号。
    pub const fn number(self) -> u32 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Rule {
    External,
    Swarm,
    Promote,
    Leap,
    Triple,
    Crown,
    Radiate,
    Gather,
    Khan,
    Resonance,
    Refresh,
    Social,
    Scholar,
    Elite,
    Copy,
    Hunter,
    Advanced,
    Race,
    Hoard,
    Reserve,
    Giant,
    Alchemy,
    Streak,
    Salary,
    Nano,
    Invite,
    Suit,
    Fragile,
    Weak,
    Inspire,
    Fast,
    Knife,
    Pistol,
    Ticket,
    Fire,
    Frost,
    Party,
    Memory,
    Break,
    Combo,
    Poison,
    Lucky,
    Turbo,
    Challenge,
    FrontExpert,
    BackExpert,
    Flower,
    Skates,
    Ultimate,
    Armor,
    Doctor,
    Guardian,
    SpeedExpert,
    Torch,
    Stimulant,
    BasicElite,
    SkillElite,
    Reaper,
    Apprentice,
    JointFollowUp,
    StarOath,
    Gravity,
    EvenFormation,
    Legacy,
    Dream,
    Retreat,
    Usurper,
    Boots,
    SunStride,
    DrySea,
    Motivator,
    FourD,
    BlueStar,
    Scapegoat,
    Overload,
    SocialMaster,
    LuckyHero,
    Treasure,
    Soul,
    Eye,
    Savior,
    Destiny,
    SitUps,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Definition {
    pub(super) rule: Rule,
    difficulty: u8,
}

macro_rules! catalog {
    ($($id:literal, $name:literal, $rule:ident, $difficulty:literal;)+) => {
        const ORDER:[SpotlightId;82]=[$(SpotlightId($id)),+];

        impl SpotlightId {
            fn definition(self)->Option<Definition>{
                match self.0 {
                    $($id=>Some(Definition{rule:Rule::$rule,difficulty:$difficulty}),)+
                    _=>None,
                }
            }
        }

        #[cfg(feature="diagnostics")]
        pub(crate) fn name(id:u32)->Option<&'static str>{
            match id { $($id=>Some($name),)+ _=>None }
        }
    }
}

// 行序是固定种子的抽样顺序。新增光环时保留旧行的相对位置。
catalog! {
    100000, "蚁群效应", Swarm, 0;
    100100, "刷新视界", Refresh, 0;
    100101, "社交达人", Social, 0;
    100102, "战场学者", Scholar, 0;
    100103, "战场学者·精英", Elite, 0;
    100104, "自我拷贝", Copy, 0;
    100105, "领猎人", Hunter, 5;
    100106, "刷新视界·进阶", Advanced, 0;
    100107, "与死神赛跑", Race, 0;
    100108, "囤金勇者", Hoard, 0;
    100200, "全勤底薪", Salary, 3;
    100201, "纳米改件", Nano, 0;
    100202, "邀请函", Invite, 0;
    100203, "共生战衣", Suit, 0;
    100204, "脆弱杀手", Fragile, 0;
    100205, "虚弱猎手", Weak, 0;
    100206, "信心激励", Inspire, 0;
    100207, "飞速进场", Fast, 0;
    100301, "终结火铳", Fire, 0;
    100302, "渐冻寒潮", Frost, 0;
    100303, "疾行派对客", Party, 0;
    100304, "追忆回唤者", Memory, 0;
    100305, "伤痕击破者", Break, 0;
    100306, "乱披风拳法", Combo, 0;
    100400, "天选幸运儿", Lucky, 0;
    100401, "涡轮增压", Turbo, 0;
    100402, "遇强则强", Challenge, 0;
    100403, "前台专家", FrontExpert, 0;
    100404, "后台专家", BackExpert, 0;
    100405, "花团锦簇", Flower, 0;
    100406, "如履添翼", Skates, 3;
    100407, "终结精英", Ultimate, 3;
    100410, "守阵者", Guardian, 0;
    100600, "收割者", Reaper, 0;
    100900, "黑洞引力", Gravity, 0;
    110101, "富翁的梦泡", Dream, 3;
    110201, "弑君王储", Usurper, 3;
    110301, "逐日", SunStride, 3;
    110302, "枯海行者", DrySea, 3;
    110303, "心灵激励师", Motivator, 3;
    110901, "闪耀蓝星", BlueStar, 3;
    110902, "替罪羊", Scapegoat, 3;
    120101, "自我拷贝·过载", Overload, 5;
    120201, "幸运勇者", LuckyHero, 5;
    120401, "灵魂打击者", Soul, 5;
    120901, "风眼骑士", Eye, 5;
    120902, "救世主", Savior, 5;
    130101, "命定主角", Destiny, 8;
    130501, "仰卧起坐", SitUps, 5;
    100408, "重甲护卫", Armor, 0;
    120202, "苦战寻宝", Treasure, 5;
    100001, "一瞬提拔", Promote, 0;
    100002, "双数跃迁", Leap, 0;
    110001, "双数成阵", EvenFormation, 3;
    100003, "三项冠军", Triple, 3;
    100004, "五冕之王", Crown, 0;
    100409, "天才医师", Doctor, 0;
    110002, "意志传承", Legacy, 3;
    100411, "速度专家", SpeedExpert, 3;
    100208, "刀具收藏家", Knife, 0;
    100209, "枪炮收藏家", Pistol, 0;
    110202, "靴履收藏家", Boots, 3;
    120102, "社交大师", SocialMaster, 5;
    100414, "普攻精英", BasicElite, 0;
    100415, "战技精英", SkillElite, 0;
    100307, "毒药专家", Poison, 0;
    100800, "连携追击", JointFollowUp, 0;
    100300, "战技点奖池", Ticket, 0;
    110801, "四维狂潮", FourD, 0;
    100005, "光环辐射", Radiate, 0;
    100413, "强化激素", Stimulant, 0;
    100801, "星狩誓言", StarOath, 0;
    100412, "薪火相传", Torch, 0;
    110102, "闭关", Retreat, 0;
    100110, "高傲巨人", Giant, 0;
    100006, "集气勇者", Gather, 0;
    100007, "天可汗", Khan, 0;
    100008, "全阶共鸣", Resonance, 0;
    100109, "未来增援", Reserve, 0;
    100111, "炼金术", Alchemy, 0;
    100112, "狂热连胜", Streak, 0;
    100705, "从师", Apprentice, 0;
}

impl SpotlightOption {
    /// 按图鉴编号查询 S2 的 82 个光环。
    ///
    /// ```
    /// use run_core::spotlight::SpotlightOption;
    /// assert_eq!(SpotlightOption::s2(100003).unwrap().difficulty, 3);
    /// ```
    pub fn s2(id: u32) -> Option<Self> {
        let def = SpotlightId(id).definition()?;
        Some(Self {
            id,
            difficulty: def.difficulty,
            bonuses: MemberBonuses::ZERO,
        })
    }
    /// 返回类型化的图鉴编号。
    pub const fn key(self) -> SpotlightId {
        SpotlightId(self.id)
    }
    pub(super) fn rule(self) -> Rule {
        self.key().definition().map_or(Rule::External, |d| d.rule)
    }
    /// 是否已接入 S2 对应的光环规则。
    pub fn implemented(self) -> bool {
        self.rule() != Rule::External
    }
}

pub(crate) fn lights() -> impl Iterator<Item = (SpotlightOption, usize)> {
    ORDER
        .into_iter()
        .map(|id| (SpotlightOption::s2(id.0).expect("目录包含本行"), 1))
}

impl SpotlightRecord {
    pub(super) fn rule(&self) -> Rule {
        self.rule
    }
}
