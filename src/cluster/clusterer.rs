use crate::cluster::graph::SimilarityGraph;
use crate::cluster::signals::Signal;
use crate::events::EventRecord;
use std::collections::HashMap;
use petgraph::graph::NodeIndex;
use petgraph::visit::EdgeRef;

pub struct ChangeClusterer {
    signals: Vec<Box<dyn Signal>>,
    pub resolution: f64,
    pub min_cluster_size: usize,
    last_graph: Option<SimilarityGraph>,
    last_node_comm: Option<HashMap<usize, usize>>,
}

impl ChangeClusterer {
    pub fn new() -> Self {
        Self::with_resolution(1.0)
    }

    pub fn with_resolution(resolution: f64) -> Self {
        Self {
            signals: Vec::new(),
            resolution,
            min_cluster_size: 2,
            last_graph: None,
            last_node_comm: None,
        }
    }

    pub fn add_signal(&mut self, signal: Box<dyn Signal>) {
        self.signals.push(signal);
    }

    pub fn cluster_events(&mut self, events: &[EventRecord]) -> Vec<Vec<i64>> {
        let mut graph = SimilarityGraph::new();
        for event in events {
            graph.add_event(event.id);
        }
        for signal in &self.signals {
            signal.calculate(&mut graph, events);
        }
        let node_comm = self.leiden_phase1(&graph, self.resolution);

        let mut communities: HashMap<usize, Vec<i64>> = HashMap::new();
        for (node_idx, &comm_id) in &node_comm {
            if let Some(event_id) = graph.event_id(NodeIndex::new(*node_idx)) {
                communities.entry(comm_id).or_default().push(event_id);
            }
        }

        self.last_graph = Some(graph);
        self.last_node_comm = Some(node_comm);

        communities.into_values()
            .filter(|c| c.len() >= self.min_cluster_size)
            .collect()
    }

    pub fn find_cluster_for_event(&self, event_id: i64) -> Option<usize> {
        let graph = self.last_graph.as_ref()?;
        let node_comm = self.last_node_comm.as_ref()?;
        let node_idx = graph.get_node_index(&event_id)?;
        node_comm.get(&node_idx.index()).copied()
    }

    pub fn cluster_count(&self) -> usize {
        if let Some(node_comm) = &self.last_node_comm {
            let mut communities = std::collections::HashSet::new();
            for &comm in node_comm.values() {
                communities.insert(comm);
            }
            communities.len()
        } else {
            0
        }
    }

    fn leiden_phase1(&self, graph: &SimilarityGraph, resolution: f64) -> HashMap<usize, usize> {
        let node_count = graph.graph.node_count();
        if node_count == 0 {
            return HashMap::new();
        }

        let mut total_weight: f64 = 0.0;
        for node in graph.graph.node_indices() {
            for edge in graph.graph.edges(node) {
                total_weight += edge.weight();
            }
        }
        total_weight /= 2.0;

        let mut node_comm: HashMap<usize, usize> = HashMap::new();
        for (idx, _) in graph.graph.node_indices().enumerate() {
            node_comm.insert(idx, idx);
        }

        if total_weight == 0.0 {
            return node_comm;
        }

        let mut improved = true;
        while improved {
            improved = false;

            let order: Vec<NodeIndex> = graph.graph.node_indices().collect();
            for &node in &order {
                let node_idx = node.index();
                let current_comm = node_comm[&node_idx];

                let mut best_comm = current_comm;
                let mut best_gain = 0.0;

                let neighbor_comms = self.get_neighbor_communities(graph, node, &node_comm);
                for neighbor_comm in neighbor_comms {
                    let gain = self.modularity_gain(
                        graph, node, current_comm, neighbor_comm,
                        &node_comm, total_weight, resolution,
                    );
                    if gain > best_gain {
                        best_gain = gain;
                        best_comm = neighbor_comm;
                    }
                }

                if best_comm != current_comm {
                    node_comm.insert(node_idx, best_comm);
                    improved = true;
                }
            }

            self.refine(graph, &mut node_comm, total_weight, resolution);
        }

        node_comm
    }

    fn get_neighbor_communities(
        &self,
        graph: &SimilarityGraph,
        node: NodeIndex,
        node_comm: &HashMap<usize, usize>,
    ) -> Vec<usize> {
        let mut neighbor_comms = std::collections::HashSet::new();
        neighbor_comms.insert(node_comm[&node.index()]);

        for edge in graph.graph.edges(node) {
            let neighbor = if edge.source() == node {
                edge.target()
            } else {
                edge.source()
            };
            if let Some(&comm) = node_comm.get(&neighbor.index()) {
                neighbor_comms.insert(comm);
            }
        }

        neighbor_comms.into_iter().collect()
    }

    fn modularity_gain(
        &self,
        graph: &SimilarityGraph,
        node: NodeIndex,
        current_comm: usize,
        target_comm: usize,
        node_comm: &HashMap<usize, usize>,
        total_weight: f64,
        resolution: f64,
    ) -> f64 {
        let m2 = 2.0 * total_weight;
        if m2 == 0.0 {
            return 0.0;
        }

        let mut ki_in_target = 0.0;
        let mut ki_in_current = 0.0;
        let mut ki_total = 0.0;

        for edge in graph.graph.edges(node) {
            let neighbor = if edge.source() == node {
                edge.target()
            } else {
                edge.source()
            };
            let weight = edge.weight();
            ki_total += weight;

            if let Some(&comm) = node_comm.get(&neighbor.index()) {
                if comm == target_comm {
                    ki_in_target += weight;
                }
                if comm == current_comm {
                    ki_in_current += weight;
                }
            }
        }

        let mut sigma_target = 0.0;
        let mut sigma_current = 0.0;
        for &comm in node_comm.values() {
            if comm == target_comm {
                sigma_target += 1.0;
            }
            if comm == current_comm {
                sigma_current += 1.0;
            }
        }

        let gain = resolution * (ki_in_target - ki_in_current) / m2
            - (sigma_target * ki_total) / (m2 * m2)
            + (sigma_current * ki_total) / (m2 * m2);

        gain
    }

    fn refine(
        &self,
        graph: &SimilarityGraph,
        node_comm: &mut HashMap<usize, usize>,
        total_weight: f64,
        resolution: f64,
    ) {
        let mut local_improved = true;
        while local_improved {
            local_improved = false;
            let order: Vec<NodeIndex> = graph.graph.node_indices().collect();

            for &node in &order {
                let node_idx = node.index();
                let current_comm = node_comm[&node_idx];
                let local_comms = self.get_local_community(graph, node, node_comm);

                let mut best_comm = current_comm;
                let mut best_gain = 0.0;

                for local_comm in local_comms {
                    if local_comm == current_comm {
                        continue;
                    }
                    let gain = self.local_modularity_gain(
                        graph, node, current_comm, local_comm,
                        node_comm, total_weight, resolution,
                    );
                    if gain > best_gain {
                        best_gain = gain;
                        best_comm = local_comm;
                    }
                }

                if best_comm != current_comm {
                    node_comm.insert(node_idx, best_comm);
                    local_improved = true;
                }
            }
        }
    }

    fn get_local_community(
        &self,
        graph: &SimilarityGraph,
        node: NodeIndex,
        node_comm: &HashMap<usize, usize>,
    ) -> Vec<usize> {
        let mut communities = std::collections::HashSet::new();
        let node_comm_id = node_comm[&node.index()];
        communities.insert(node_comm_id);

        for edge in graph.graph.edges(node) {
            let neighbor = if edge.source() == node {
                edge.target()
            } else {
                edge.source()
            };
            if let Some(&comm) = node_comm.get(&neighbor.index()) {
                if comm == node_comm_id {
                    for nedge in graph.graph.edges(neighbor) {
                        let nneighbor = if nedge.source() == neighbor {
                            nedge.target()
                        } else {
                            nedge.source()
                        };
                        if let Some(&ncomm) = node_comm.get(&nneighbor.index()) {
                            communities.insert(ncomm);
                        }
                    }
                }
            }
        }

        communities.into_iter().collect()
    }

    fn local_modularity_gain(
        &self,
        graph: &SimilarityGraph,
        node: NodeIndex,
        current_comm: usize,
        target_comm: usize,
        node_comm: &HashMap<usize, usize>,
        total_weight: f64,
        resolution: f64,
    ) -> f64 {
        let m2 = 2.0 * total_weight;
        if m2 == 0.0 {
            return 0.0;
        }

        let mut ki_in_target = 0.0;
        let mut ki_in_current = 0.0;
        let mut ki_total = 0.0;

        for edge in graph.graph.edges(node) {
            let neighbor = if edge.source() == node {
                edge.target()
            } else {
                edge.source()
            };
            let weight = edge.weight();
            ki_total += weight;

            if let Some(&comm) = node_comm.get(&neighbor.index()) {
                if comm == target_comm {
                    ki_in_target += weight;
                }
                if comm == current_comm {
                    ki_in_current += weight;
                }
            }
        }

        let mut nodes_in_target = 0.0;
        let mut nodes_in_current = 0.0;
        for &comm in node_comm.values() {
            if comm == target_comm {
                nodes_in_target += 1.0;
            }
            if comm == current_comm {
                nodes_in_current += 1.0;
            }
        }

        let gain = resolution * (ki_in_target - ki_in_current) / m2
            - (nodes_in_target * ki_total) / (m2 * m2)
            + (nodes_in_current * ki_total) / (m2 * m2);

        gain
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_empty_graph() {
        let clusterer = ChangeClusterer::new();
        let graph = SimilarityGraph::new();
        let communities = clusterer.leiden_phase1(&graph, 1.0);
        assert!(communities.is_empty());
    }

    #[test]
    fn test_find_cluster_for_event() {
        let mut events = Vec::new();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos() as i64;

        for i in 1..=3 {
            let path = std::path::PathBuf::from(format!("file_{}.rs", i));
            let content = format!("fn func_{}() {{}}", i);
            let hash: [u8; 32] = blake3::hash(content.as_bytes()).into();
            events.push(EventRecord::new(
                i, now, "main".to_string(), None,
                crate::events::Event::CreateFile { path, content_hash: hash, size: content.len() as u64 },
            ));
        }

        let mut clusterer = ChangeClusterer::new();
        clusterer.min_cluster_size = 1;
        let _clusters = clusterer.cluster_events(&events);

        let cluster = clusterer.find_cluster_for_event(1);
        assert!(cluster.is_some());

        let count = clusterer.cluster_count();
        assert!(count >= 1);
    }
}
