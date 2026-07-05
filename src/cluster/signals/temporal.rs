use crate::cluster::signals::Signal;
use crate::cluster::graph::SimilarityGraph;
use crate::events::EventRecord;
use std::collections::HashMap;

pub struct TemporalSignal {
    pub decay_half_life: i64,
    pub min_similarity: f64,
}

impl TemporalSignal {
    pub fn new(decay_half_life_secs: i64) -> Self {
        Self {
            decay_half_life: decay_half_life_secs,
            min_similarity: 0.05,
        }
    }

    fn calculate_time_weight(&self, dt: i64) -> f64 {
        if dt <= 0 { return 1.0; }
        let decay_factor = (dt as f64 / self.decay_half_life as f64).ln() / 2.0;
        (-(decay_factor)).exp()
    }
}

impl Signal for TemporalSignal {
    fn calculate(&self, graph: &mut SimilarityGraph, events: &[EventRecord]) {
        let mut time_windows: HashMap<i64, Vec<i64>> = HashMap::new();
        for event in events {
            let window_start = (event.timestamp / 3600) * 3600;
            time_windows.entry(window_start).or_default().push(event.id);
        }

        for window_events in time_windows.values() {
            for i in 0..window_events.len() {
                for j in (i + 1)..window_events.len() {
                    let mut total_weight = 0.0;
                    
                    for event_i in events.iter().filter(|e| e.id == window_events[i]) {
                        for event_j in events.iter().filter(|e| e.id == window_events[j]) {
                            let dt = (event_i.timestamp - event_j.timestamp).abs();
                            total_weight += self.calculate_time_weight(dt);
                        }
                    }
                    
                    if total_weight > self.min_similarity {
                        graph.add_edge(window_events[i], window_events[j], total_weight);
                    }
                }
            }
        }
    }
}
