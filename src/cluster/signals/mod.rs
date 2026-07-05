pub mod temporal;
pub mod dependency;
pub mod symbol;
pub mod co_change;
pub mod structural;
pub mod similarity;
pub mod rename;

use crate::cluster::graph::SimilarityGraph;

pub use temporal::TemporalSignal;
pub use dependency::DependencySignal;
pub use symbol::SymbolSignal;
pub use co_change::CoChangeSignal;
pub use structural::StructuralSignal;
pub use similarity::SimilaritySignal;
pub use rename::RenameSignal;

pub trait Signal {
    fn calculate(&self, graph: &mut SimilarityGraph, events: &[crate::events::EventRecord]);
}
