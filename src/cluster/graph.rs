use petgraph::graph::{NodeIndex, UnGraph};
use std::collections::HashMap;
use crate::events::EventId;

pub type EventNodeIndex = NodeIndex;

pub struct SimilarityGraph {
    pub graph: UnGraph<EventId, f64>,
    node_map: HashMap<EventId, EventNodeIndex>,
}

impl SimilarityGraph {
    pub fn new() -> Self {
        Self {
            graph: UnGraph::new_undirected(),
            node_map: HashMap::new(),
        }
    }

    pub fn add_event(&mut self, event_id: EventId) -> EventNodeIndex {
        if let Some(&idx) = self.node_map.get(&event_id) {
            idx
        } else {
            let idx = self.graph.add_node(event_id);
            self.node_map.insert(event_id, idx);
            idx
        }
    }

    pub fn add_edge(&mut self, id_a: EventId, id_b: EventId, weight: f64) {
        let idx_a = self.add_event(id_a);
        let idx_b = self.add_event(id_b);
        
        if let Some(edge) = self.graph.find_edge(idx_a, idx_b) {
            if let Some(w) = self.graph.edge_weight_mut(edge) {
                *w += weight;
            }
        } else {
            self.graph.add_edge(idx_a, idx_b, weight);
        }
    }

    pub fn get_node_index(&self, event_id: &EventId) -> Option<EventNodeIndex> {
        self.node_map.get(event_id).copied()
    }

    pub fn event_id(&self, idx: EventNodeIndex) -> Option<EventId> {
        self.graph.node_weight(idx).copied()
    }
}
