//! 用独立安装上下文核对声明名、实际场景键和读写目标。
use battle_core::{
    expression::Expression,
    model::{Effect, Target},
    variables::{VariableDefinition, VariableRegistrar},
};

#[derive(Default)]
struct Registrar(Vec<(String, f64)>);

impl VariableRegistrar for Registrar {
    fn variable(&mut self, name: &'static str, initial: f64) -> Result<String, String> {
        let key = format!("scope.{name}");
        if self.0.iter().any(|(k, _)| k == &key) {
            return Err(key);
        }
        self.0.push((key.clone(), initial));
        Ok(key)
    }
}

battle_core::variables! {
    Fields(enabled: bool) prefix "unit." {
        count = if enabled { 3. } else { 0. };
        turns as "remaining" = 1.;
    }
}

#[test]
fn variables_bind_scoped_names_and_reuse_them_for_reads_and_writes() {
    assert_eq!(Fields::NAMES, ["unit.count", "remaining"]);
    assert_eq!(Fields::definitions(false)[0].initial, 0.);
    let mut setup = Registrar::default();
    let vars = Fields::bind(&mut setup, true).unwrap();
    assert_eq!(
        setup.0,
        [
            ("scope.unit.count".to_owned(), 3.),
            ("scope.remaining".to_owned(), 1.)
        ]
    );
    assert!(matches!(vars.count.read(), Expression::Variable { key } if key == "scope.unit.count"));
    assert!(
        matches!(vars.count.set(vars.turns.read_or(7.)), Effect::SetDynamicValue {
        key, target: Target::SelfUnit, value: Expression::VariableOrDefault { key: source, default: 7. }
    } if key == "scope.unit.count" && source == "scope.remaining")
    );
}

#[test]
fn variables_reject_invalid_definitions_before_registering_them() {
    let mut setup = Registrar::default();
    for (name, initial) in [(" ", 1.), ("count", f64::NAN), ("count", f64::INFINITY)] {
        assert!((VariableDefinition { name, initial })
            .bind(&mut setup)
            .is_err());
    }
    assert!(setup.0.is_empty());
}

#[test]
fn variables_propagate_alias_collisions_to_the_install_transaction() {
    battle_core::variables! {
        Aliases prefix "unit." {
            count = 1.;
            other as "unit.count" = 2.;
        }
    }
    let mut setup = Registrar::default();
    assert!(matches!(Aliases::bind(&mut setup), Err(key) if key == "scope.unit.count"));
    assert_eq!(setup.0, [("scope.unit.count".to_owned(), 1.)]);
}
