//! Deterministic reference road graph and closed-segment routing.

use crate::ROUTE_CAP;
use std::sync::OnceLock;

pub const ROAD_NODES: [[f64; 2]; 14] = [
    [0.0, 690.0],
    [700.0, 690.0],
    [1100.0, 690.0],
    [1600.0, 690.0],
    [2400.0, 690.0],
    [0.0, 1030.0],
    [700.0, 1030.0],
    [1100.0, 1030.0],
    [1600.0, 1030.0],
    [2400.0, 1030.0],
    [700.0, 0.0],
    [700.0, 1600.0],
    [1600.0, 0.0],
    [1600.0, 1600.0],
];

pub const ROAD_EDGES: [(u8, u8); 15] = [
    (0, 1),
    (1, 2),
    (2, 3),
    (3, 4),
    (5, 6),
    (6, 7),
    (7, 8),
    (8, 9),
    (1, 6),
    (2, 7),
    (3, 8),
    (1, 10),
    (6, 11),
    (3, 12),
    (8, 13),
];

const N: usize = ROAD_NODES.len();

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoadError {
    Node,
    Edge,
    Geometry,
    ClosureVersion,
    DuplicateEdge,
}

/// Version 1 stores only closed undirected edges of the fixed road graph.
pub const ROAD_CLOSURE_VERSION: u16 = 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoadClosureCheckpoint {
    pub version: u16,
    pub closed_edges: Vec<(u8, u8)>,
}

/// One temporary road-work edit. Endpoint direction is immaterial.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoadClosureEdit {
    pub endpoints: (u8, u8),
    pub closed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoadRoute {
    pub count: u8,
    pub nodes: [u8; ROUTE_CAP],
    pub distance: f64,
}

fn distance(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn squared(a: [f64; 2], b: [f64; 2]) -> f64 {
    let x = a[0] - b[0];
    let y = a[1] - b[1];
    x * x + y * y
}

fn valid_point(p: [f64; 2]) -> bool {
    (0.0..=2400.0).contains(&p[0]) && (0.0..=1600.0).contains(&p[1])
}

fn nearest(p: [f64; 2]) -> usize {
    let mut best = 0;
    let mut score = f64::INFINITY;
    for (i, &node) in ROAD_NODES.iter().enumerate() {
        let d = squared(p, node);
        if d < score {
            score = d;
            best = i;
        }
    }
    best
}

fn edge_index(a: u8, b: u8) -> Option<usize> {
    ROAD_EDGES
        .iter()
        .position(|&(u, v)| (u == a && v == b) || (u == b && v == a))
}

/// A closed road is a zero-width barrier. Endpoints remain accessible.
fn crosses(from: [f64; 2], to: [f64; 2], a: usize, b: usize) -> bool {
    let [ax, ay] = ROAD_NODES[a];
    let [bx, by] = ROAD_NODES[b];
    let (u, v, uu, vv, low, high, axis) = if ay == by {
        (from[0], from[1], to[0], to[1], ax.min(bx), ax.max(bx), ay)
    } else {
        (from[1], from[0], to[1], to[0], ay.min(by), ay.max(by), ax)
    };
    if u == uu && v == vv {
        return false;
    }
    if v == axis && vv == axis {
        if u > low && u < high && (uu == low || uu == high) {
            return false;
        }
        return u.min(uu).max(low) < u.max(uu).min(high);
    }
    if v == vv {
        return false;
    }
    let t = (axis - v) / (vv - v);
    if !(0.0..=1.0).contains(&t) {
        return false;
    }
    let hit = u + t * (uu - u);
    hit > low && hit < high
}

#[derive(Debug, Clone, Copy, Default)]
struct CachedPath {
    nodes: [u8; N],
    len: usize,
}

#[derive(Debug, Clone, Default)]
pub struct RoadNetwork {
    closed: [bool; 15],
    // One bounded, lazily initialized row for each source junction.
    paths: [OnceLock<[CachedPath; N]>; N],
}

impl RoadNetwork {
    pub fn set_closed(&mut self, a: u8, b: u8, closed: bool) -> Result<bool, RoadError> {
        let i = edge_index(a, b).ok_or(RoadError::Edge)?;
        let changed = self.closed[i] != closed;
        self.closed[i] = closed;
        if changed {
            self.paths = Default::default();
        }
        Ok(changed)
    }

    /// Export closed edges in ascending endpoint and then lexicographic order.
    /// Cached routes are derived state and are never saved.
    pub fn closure_checkpoint(&self) -> RoadClosureCheckpoint {
        let mut closed_edges: Vec<_> = ROAD_EDGES
            .iter()
            .zip(self.closed)
            .filter_map(|(&(a, b), closed)| closed.then_some((a.min(b), a.max(b))))
            .collect();
        closed_edges.sort_unstable();
        RoadClosureCheckpoint {
            version: ROAD_CLOSURE_VERSION,
            closed_edges,
        }
    }

    /// Replace all closures atomically. Input may be unsorted or use either
    /// direction; repeated undirected edges, nonexistent edges, and unknown
    /// versions are invalid. An empty checkpoint reopens every road.
    /// Returns whether the graph changed.
    pub fn restore_closures(
        &mut self,
        checkpoint: &RoadClosureCheckpoint,
    ) -> Result<bool, RoadError> {
        if checkpoint.version != ROAD_CLOSURE_VERSION {
            return Err(RoadError::ClosureVersion);
        }
        let mut closed = [false; ROAD_EDGES.len()];
        for &(a, b) in &checkpoint.closed_edges {
            let i = edge_index(a, b).ok_or(RoadError::Edge)?;
            if closed[i] {
                return Err(RoadError::DuplicateEdge);
            }
            closed[i] = true;
        }
        Ok(self.commit_closures(closed))
    }

    /// Apply sparse road-work edits as one graph change. Others are untouched.
    /// Invalid or repeated undirected edges leave both closures and cached routes
    /// unchanged; a valid no-op also keeps warm caches.
    pub fn edit_closures(&mut self, edits: &[RoadClosureEdit]) -> Result<bool, RoadError> {
        let mut closed = self.closed;
        let mut seen = [false; ROAD_EDGES.len()];
        for &RoadClosureEdit {
            endpoints: (a, b),
            closed: value,
        } in edits
        {
            let i = edge_index(a, b).ok_or(RoadError::Edge)?;
            if seen[i] {
                return Err(RoadError::DuplicateEdge);
            }
            seen[i] = true;
            closed[i] = value;
        }
        Ok(self.commit_closures(closed))
    }

    fn commit_closures(&mut self, closed: [bool; ROAD_EDGES.len()]) -> bool {
        if closed == self.closed {
            return false;
        }
        self.closed = closed;
        self.paths = Default::default();
        true
    }

    pub fn any_closed(&self) -> bool {
        self.closed.iter().any(|&v| v)
    }

    pub fn blocked_leg(&self, from: [f64; 2], to: [f64; 2]) -> bool {
        ROAD_EDGES
            .iter()
            .zip(self.closed)
            .any(|(&(a, b), closed)| closed && crosses(from, to, usize::from(a), usize::from(b)))
    }

    /// Dijkstra with strict relaxation and ascending node tie-breaking.
    /// All destinations from a source share the same predecessor tree.
    fn paths_from(&self, start: usize) -> [CachedPath; N] {
        let mut d = [f64::INFINITY; N];
        let mut prev = [None; N];
        let mut used = [false; N];
        d[start] = 0.0;
        for _ in 0..N {
            let mut u = None;
            let mut best = f64::INFINITY;
            for i in 0..N {
                if !used[i] && d[i] < best {
                    best = d[i];
                    u = Some(i);
                }
            }
            let Some(u) = u else { break };
            used[u] = true;
            for (i, &(a, b)) in ROAD_EDGES.iter().enumerate() {
                if self.closed[i] {
                    continue;
                }
                let (a, b) = (usize::from(a), usize::from(b));
                let v = if a == u {
                    b
                } else if b == u {
                    a
                } else {
                    continue;
                };
                let cost = d[u] + distance(ROAD_NODES[u], ROAD_NODES[v]);
                if cost < d[v] {
                    d[v] = cost;
                    prev[v] = Some(u);
                }
            }
        }
        std::array::from_fn(|end| {
            let mut path = CachedPath::default();
            let mut v = end;
            path.nodes[0] = end as u8;
            path.len = 1;
            while v != start {
                let Some(p) = prev[v] else {
                    return CachedPath::default();
                };
                v = p;
                path.nodes[path.len] = v as u8;
                path.len += 1;
            }
            path.nodes[..path.len].reverse();
            path
        })
    }

    fn cached_path(&self, start: usize, end: usize) -> &[u8] {
        let row = self.paths[start].get_or_init(|| self.paths_from(start));
        &row[end].nodes[..row[end].len]
    }

    pub fn path(&self, start: u8, end: u8) -> Result<Vec<u8>, RoadError> {
        let start = usize::from(start);
        let end = usize::from(end);
        if start >= N || end >= N {
            return Err(RoadError::Node);
        }
        Ok(self.cached_path(start, end).to_vec())
    }

    fn access(&self, p: [f64; 2], n: usize, reverse: bool, expand: bool) -> Vec<usize> {
        let clear = |i: usize| {
            let node = ROAD_NODES[i];
            if reverse {
                !self.blocked_leg(node, p)
            } else {
                !self.blocked_leg(p, node)
            }
        };
        if clear(n) && (!expand || squared(p, ROAD_NODES[n]) < 1e-8) {
            return vec![n];
        }
        (0..N).filter(|&i| clear(i)).collect()
    }

    fn search(&self, from: [f64; 2], to: [f64; 2], starts: &[usize], ends: &[usize]) -> Vec<u8> {
        let mut best = f64::INFINITY;
        let mut path: &[u8] = &[];
        for &u in starts {
            for &v in ends {
                let candidate = self.cached_path(u, v);
                if candidate.is_empty() || candidate.len() > ROUTE_CAP {
                    continue;
                }
                let mut cost = distance(from, ROAD_NODES[u]) + distance(to, ROAD_NODES[v]);
                for pair in candidate.windows(2) {
                    cost += distance(
                        ROAD_NODES[usize::from(pair[0])],
                        ROAD_NODES[usize::from(pair[1])],
                    );
                }
                if cost < best {
                    best = cost;
                    path = candidate;
                }
            }
        }
        path.to_vec()
    }

    pub fn plan_path(&self, from: [f64; 2], to: [f64; 2]) -> Result<Vec<u8>, RoadError> {
        if !valid_point(from) || !valid_point(to) {
            return Err(RoadError::Geometry);
        }
        let start = nearest(from);
        let end = nearest(to);
        if self.any_closed()
            && start != end
            && squared(from, ROAD_NODES[start]) < 1e-8
            && ROAD_EDGES.iter().zip(self.closed).all(|(&(a, b), closed)| {
                (usize::from(a) != start && usize::from(b) != start) || closed
            })
        {
            return Ok(Vec::new());
        }
        let starts = self.access(from, start, false, false);
        let ends = self.access(to, end, true, false);
        let mut path = self.search(from, to, &starts, &ends);
        if path.is_empty() && self.any_closed() {
            let starts = self.access(from, start, false, true);
            let ends = self.access(to, end, true, true);
            path = self.search(from, to, &starts, &ends);
        }
        Ok(path)
    }

    /// Same direct-route threshold and unreachable sentinel as the reference.
    pub fn plan(&self, from: [f64; 2], to: [f64; 2]) -> Result<RoadRoute, RoadError> {
        if !valid_point(from) || !valid_point(to) {
            return Err(RoadError::Geometry);
        }
        let mut route = RoadRoute {
            count: 0,
            nodes: [0; ROUTE_CAP],
            distance: distance(from, to),
        };
        if !self.any_closed() && route.distance < 320.0 {
            return Ok(route);
        }
        let path = self.plan_path(from, to)?;
        if path.is_empty() {
            route.count = 255;
            return Ok(route);
        }
        route.count = path.len() as u8;
        route.nodes[..path.len()].copy_from_slice(&path);
        let mut metres = distance(from, ROAD_NODES[usize::from(path[0])]);
        for pair in path.windows(2) {
            metres += distance(
                ROAD_NODES[usize::from(pair[0])],
                ROAD_NODES[usize::from(pair[1])],
            );
        }
        metres += distance(
            to,
            ROAD_NODES[usize::from(*path.last().expect("nonempty path"))],
        );
        route.distance = metres;
        Ok(route)
    }

    /// Distributed lanes only on an entirely open network.
    pub fn junction(&self, node: u8, id: u32) -> Result<[f64; 2], RoadError> {
        let [x, y] = *ROAD_NODES.get(usize::from(node)).ok_or(RoadError::Node)?;
        if self.any_closed() {
            return Ok([x, y]);
        }
        let slot = id.wrapping_mul(2_654_435_761) % 49;
        Ok([
            (x + (f64::from(slot % 7) - 3.0) * 4.0).clamp(0.0, 2400.0),
            (y + (f64::from(slot / 7) - 3.0) * 4.0).clamp(0.0, 1600.0),
        ])
    }
}

#[cfg(feature = "legacy-full")]
impl From<RoadRoute> for crate::decision_transaction::RouteProposal {
    fn from(route: RoadRoute) -> Self {
        Self {
            count: route.count,
            nodes: route.nodes,
            distance: route.distance,
        }
    }
}

#[cfg(test)]
mod cache_tests {
    use super::*;

    #[test]
    fn caches_by_source_and_invalidates_only_on_topology_change() {
        let mut road = RoadNetwork::default();
        assert_eq!(road.path(0, 1).unwrap(), vec![0, 1]);
        assert!(road.paths[0].get().is_some());
        assert!(road.paths[1].get().is_none());
        assert!(!road.set_closed(0, 1, false).unwrap());
        assert!(road.paths[0].get().is_some());
        assert!(road.set_closed(0, 1, true).unwrap());
        assert!(road.paths.iter().all(|row| row.get().is_none()));
        assert!(road.path(0, 1).unwrap().is_empty());
        assert_eq!(road.path(0, 0).unwrap(), vec![0]);
        assert!(road.set_closed(1, 0, false).unwrap());
        assert_eq!(road.path(0, 1).unwrap(), vec![0, 1]);
    }

    #[test]
    fn batch_invalidates_warm_cache_only_on_real_change() {
        let mut road = RoadNetwork::default();
        road.path(1, 2).unwrap();
        road.path(2, 1).unwrap();
        let open = RoadClosureEdit {
            endpoints: (1, 2),
            closed: false,
        };
        let close = RoadClosureEdit {
            closed: true,
            ..open
        };
        assert_eq!(road.edit_closures(&[open]), Ok(false));
        assert_eq!(
            road.edit_closures(&[close, open]),
            Err(RoadError::DuplicateEdge)
        );
        assert!(road.paths[1].get().is_some());
        assert!(road.paths[2].get().is_some());
        assert_eq!(road.edit_closures(&[close]), Ok(true));
        assert!(road.paths.iter().all(|row| row.get().is_none()));
    }

    #[test]
    fn warm_and_cold_routes_agree_after_cloning_and_closures() {
        let mut road = RoadNetwork::default();
        road.set_closed(1, 2, true).unwrap();
        let routes: Vec<_> = (0..N as u8)
            .flat_map(|start| (0..N as u8).map(move |end| (start, end)))
            .map(|(start, end)| road.path(start, end).unwrap())
            .collect();
        let cloned = road.clone();
        let mut fresh = RoadNetwork::default();
        fresh.set_closed(1, 2, true).unwrap();
        for (index, expected) in routes.iter().enumerate() {
            let start = (index / N) as u8;
            let end = (index % N) as u8;
            assert_eq!(&cloned.path(start, end).unwrap(), expected);
            assert_eq!(&fresh.path(start, end).unwrap(), expected);
        }
    }
}
