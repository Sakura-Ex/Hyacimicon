/// 4.7 GridFightClaraEnhance 的已选条目。运营端传入实际选择，保留重复战备升级。
#[derive(Clone, Debug, Default)]
pub struct SvarogBuild {
    pub enhancements: Vec<u32>,
}

impl SvarogBuild {
    pub fn has(&self, id: u32) -> bool {
        self.enhancements.contains(&id)
    }

    pub fn validate(&self) -> Result<(), String> {
        let mut selected = std::collections::BTreeSet::new();
        for &id in &self.enhancements {
            match id {
                4001 => continue,
                1001..=1006 | 2001..=2006 | 3001..=3009 | 5001 => (),
                _ => return Err(format!("unknown Svarog enhancement {id}")),
            }
            if !selected.insert(id) {
                return Err(format!("duplicate Svarog enhancement {id}"));
            }
        }
        Ok(())
    }
}
