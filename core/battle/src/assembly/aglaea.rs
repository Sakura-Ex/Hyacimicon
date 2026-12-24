use super::*;
use crate::characters::remembrance::aglaea::assembly;
use crate::currency_wars::characters::remembrance::aglaea;

impl Scenario {
    /// 在单角色场景中安装货币战争形态，星级取一至三星。
    pub fn add_aglaea(&mut self, owner: &str, stars: u8, build: AglaeaBuild) -> Result<(), String> {
        self.assemble_individual(owner, |scene| {
            aglaea::install_build(scene, stars, build, false)
        })
    }

    /// 在单角色场景中安装本体与衣匠。
    pub fn add_base_aglaea(&mut self, owner: &str, build: AglaeaBuild) -> Result<(), String> {
        self.assemble_individual(owner, |scene| assembly::install_build(scene, build, false))
    }
}
