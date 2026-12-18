use pkgfussel_cargo::CargoEcosystem;
use pkgfussel_composer::ComposerEcosystem;
use pkgfussel_core::{Ecosystem, EcosystemKind};
use pkgfussel_gradle::JavaEcosystem;
use pkgfussel_node::NodeEcosystem;

/// Every ecosystem the app supports, in the order their views are shown.
pub const ALL: &[&dyn Ecosystem] = &[&NodeEcosystem, &CargoEcosystem, &ComposerEcosystem, &JavaEcosystem];

pub fn of(kind: EcosystemKind) -> &'static dyn Ecosystem {
    match kind {
        EcosystemKind::Node => &NodeEcosystem,
        EcosystemKind::Rust => &CargoEcosystem,
        EcosystemKind::Php => &ComposerEcosystem,
        EcosystemKind::Java | EcosystemKind::Kotlin => &JavaEcosystem,
    }
}
