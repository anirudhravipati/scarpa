//! Tiny true-size 2D plan model for the spike, in world millimetres (y up).
//!
//! This is deliberately not the Scarpa document model: Blood owns the real plan, exact
//! geometry and the display list. Here it only gives the viewport real geometry to draw
//! and pick (segments, polylines, arcs, circles, a fill and one PROPOSED ghost).

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pt {
    pub x: f64,
    pub y: f64,
}

impl Pt {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    pub fn distance(self, other: Pt) -> f64 {
        ((self.x - other.x).powi(2) + (self.y - other.y).powi(2)).sqrt()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntityState {
    Issued,
    /// Always drawn as the fixed purple dashed ghost; never an issued style.
    Proposed,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Segment {
        a: Pt,
        b: Pt,
    },
    Polyline {
        pts: Vec<Pt>,
        closed: bool,
    },
    /// Circular arc, world degrees, counter-clockwise positive (`sweep_deg` signed).
    Arc {
        center: Pt,
        radius: f64,
        start_deg: f64,
        sweep_deg: f64,
    },
    Circle {
        center: Pt,
        radius: f64,
    },
    /// Filled closed polygon (room tint).
    Fill {
        pts: Vec<Pt>,
    },
}

#[derive(Clone, Debug)]
pub struct PlanEntity {
    pub id: String,
    pub layer: String,
    pub shape: Shape,
    /// Stroke width in device-independent pixels (a paper-pen proxy for the spike).
    pub pen_px: f32,
    pub state: EntityState,
}

impl PlanEntity {
    pub fn issued(id: &str, layer: &str, shape: Shape, pen_px: f32) -> Self {
        Self {
            id: id.to_string(),
            layer: layer.to_string(),
            shape,
            pen_px,
            state: EntityState::Issued,
        }
    }

    pub fn proposed(id: &str, layer: &str, shape: Shape, pen_px: f32) -> Self {
        Self {
            id: id.to_string(),
            layer: layer.to_string(),
            shape,
            pen_px,
            state: EntityState::Proposed,
        }
    }

    /// Conservative world AABB `(min, max)`.
    pub fn aabb(&self) -> (Pt, Pt) {
        match &self.shape {
            Shape::Segment { a, b } => (min_pt(*a, *b), max_pt(*a, *b)),
            Shape::Polyline { pts, .. } | Shape::Fill { pts } => {
                let mut min = pts[0];
                let mut max = pts[0];
                for p in &pts[1..] {
                    min = min_pt(min, *p);
                    max = max_pt(max, *p);
                }
                (min, max)
            }
            Shape::Arc { center, radius, .. } | Shape::Circle { center, radius } => (
                Pt::new(center.x - radius, center.y - radius),
                Pt::new(center.x + radius, center.y + radius),
            ),
        }
    }

    /// World distance from `p` to the drawn geometry (not the fill interior).
    pub fn distance_to(&self, p: Pt) -> f64 {
        match &self.shape {
            Shape::Fill { .. } => f64::INFINITY,
            Shape::Segment { a, b } => dist_point_segment(p, *a, *b),
            Shape::Polyline { pts, closed } => {
                let mut best = f64::INFINITY;
                for w in pts.windows(2) {
                    best = best.min(dist_point_segment(p, w[0], w[1]));
                }
                if *closed && pts.len() > 2 {
                    best = best.min(dist_point_segment(p, pts[pts.len() - 1], pts[0]));
                }
                best
            }
            Shape::Circle { center, radius } => (p.distance(*center) - radius).abs(),
            Shape::Arc { center, radius, start_deg, sweep_deg } => {
                let radial = (p.distance(*center) - radius).abs();
                if radial > 0.0 && !angle_within_arc(p, *center, *start_deg, *sweep_deg) {
                    // Distance to the nearer arc end point.
                    let a0 = start_deg.to_radians();
                    let a1 = (start_deg + sweep_deg).to_radians();
                    let p0 = Pt::new(center.x + radius * a0.cos(), center.y + radius * a0.sin());
                    let p1 = Pt::new(center.x + radius * a1.cos(), center.y + radius * a1.sin());
                    return p.distance(p0).min(p.distance(p1));
                }
                radial
            }
        }
    }
}

fn min_pt(a: Pt, b: Pt) -> Pt {
    Pt::new(a.x.min(b.x), a.y.min(b.y))
}

fn max_pt(a: Pt, b: Pt) -> Pt {
    Pt::new(a.x.max(b.x), a.y.max(b.y))
}

pub fn dist_point_segment(p: Pt, a: Pt, b: Pt) -> f64 {
    let abx = b.x - a.x;
    let aby = b.y - a.y;
    let len2 = abx * abx + aby * aby;
    if len2 == 0.0 {
        return p.distance(a);
    }
    let t = (((p.x - a.x) * abx + (p.y - a.y) * aby) / len2).clamp(0.0, 1.0);
    let q = Pt::new(a.x + abx * t, a.y + aby * t);
    p.distance(q)
}

fn angle_within_arc(p: Pt, center: Pt, start_deg: f64, sweep_deg: f64) -> bool {
    let angle = (p.y - center.y).atan2(p.x - center.x).to_degrees();
    let norm = |v: f64| ((v % 360.0) + 360.0) % 360.0;
    if sweep_deg >= 0.0 {
        let rel = norm(angle - start_deg);
        rel <= sweep_deg + 1e-9
    } else {
        let rel = norm(start_deg - angle);
        rel <= -sweep_deg + 1e-9
    }
}

#[derive(Clone, Debug)]
pub struct Plan {
    pub entities: Vec<PlanEntity>,
    next_line: u32,
    next_circle: u32,
}

impl Default for Plan {
    fn default() -> Self {
        Self::sample()
    }
}

impl Plan {
    /// A small authored studio plan: 8 m x 5 m room, partition with a 900 mm door, a column,
    /// a round table and one PROPOSED screen (dashed purple ghost) outside the east wall.
    pub fn sample() -> Self {
        let entities = vec![
            PlanEntity::issued(
                "room-floor",
                "FILL",
                Shape::Fill {
                    pts: vec![
                        Pt::new(0.0, 0.0),
                        Pt::new(8000.0, 0.0),
                        Pt::new(8000.0, 5000.0),
                        Pt::new(0.0, 5000.0),
                    ],
                },
                0.0,
            ),
            PlanEntity::issued(
                "walls",
                "WALLS",
                Shape::Polyline {
                    pts: vec![
                        Pt::new(0.0, 0.0),
                        Pt::new(8000.0, 0.0),
                        Pt::new(8000.0, 5000.0),
                        Pt::new(0.0, 5000.0),
                    ],
                    closed: true,
                },
                1.6,
            ),
            PlanEntity::issued(
                "partition-1",
                "WALLS",
                Shape::Segment { a: Pt::new(3000.0, 0.0), b: Pt::new(3000.0, 900.0) },
                1.2,
            ),
            PlanEntity::issued(
                "partition-2",
                "WALLS",
                Shape::Polyline {
                    pts: vec![Pt::new(3000.0, 1800.0), Pt::new(5200.0, 1800.0), Pt::new(5200.0, 5000.0)],
                    closed: false,
                },
                1.2,
            ),
            PlanEntity::issued(
                "door-leaf",
                "DOORS",
                Shape::Segment { a: Pt::new(3000.0, 900.0), b: Pt::new(2100.0, 900.0) },
                1.0,
            ),
            PlanEntity::issued(
                "door-swing",
                "DOORS",
                Shape::Arc { center: Pt::new(3000.0, 900.0), radius: 900.0, start_deg: 90.0, sweep_deg: 90.0 },
                0.9,
            ),
            PlanEntity::issued(
                "column-1",
                "COLUMNS",
                Shape::Circle { center: Pt::new(6400.0, 2500.0), radius: 450.0 },
                1.2,
            ),
            PlanEntity::issued(
                "table-1",
                "FURNITURE",
                Shape::Circle { center: Pt::new(1400.0, 3400.0), radius: 600.0 },
                0.9,
            ),
            PlanEntity::proposed(
                "proposed-screen",
                "PROPOSED",
                Shape::Polyline {
                    pts: vec![
                        Pt::new(8000.0, 1500.0),
                        Pt::new(9200.0, 1500.0),
                        Pt::new(9200.0, 3500.0),
                        Pt::new(8000.0, 3500.0),
                    ],
                    closed: true,
                },
                1.1,
            ),
        ];
        Self { entities, next_line: 1, next_circle: 1 }
    }

    pub fn entity(&self, id: &str) -> Option<&PlanEntity> {
        self.entities.iter().find(|e| e.id == id)
    }

    pub fn bounds(&self) -> Option<(Pt, Pt)> {
        let mut iter = self.entities.iter().map(PlanEntity::aabb);
        let (mut min, mut max) = iter.next()?;
        for (a, b) in iter {
            min = min_pt(min, a);
            max = max_pt(max, b);
        }
        Some((min, max))
    }

    /// Topmost entity whose drawn stroke is within `tol_world` of `p` (reverse draw order).
    pub fn hit_test(&self, p: Pt, tol_world: f64) -> Option<String> {
        self.entities
            .iter()
            .rev()
            .find(|e| e.distance_to(p) <= tol_world)
            .map(|e| e.id.clone())
    }

    pub fn add_line(&mut self, a: Pt, b: Pt) -> String {
        let id = format!("line-{}", self.next_line);
        self.next_line += 1;
        self.entities.push(PlanEntity::issued(&id, "DRAW", Shape::Segment { a, b }, 1.0));
        id
    }

    pub fn add_circle(&mut self, center: Pt, radius: f64) -> String {
        let id = format!("circle-{}", self.next_circle);
        self.next_circle += 1;
        self.entities
            .push(PlanEntity::issued(&id, "DRAW", Shape::Circle { center, radius }, 1.0));
        id
    }

    pub fn counts(&self) -> (usize, usize) {
        let proposed = self.entities.iter().filter(|e| e.state == EntityState::Proposed).count();
        (self.entities.len() - proposed, proposed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_bounds_include_the_proposed_ghost() {
        let plan = Plan::sample();
        let (min, max) = plan.bounds().unwrap();
        assert_eq!(min, Pt::new(0.0, 0.0));
        assert_eq!(max, Pt::new(9200.0, 5000.0));
        assert_eq!(plan.counts(), (8, 1));
    }

    #[test]
    fn hit_test_finds_wall_circle_and_arc() {
        let plan = Plan::sample();
        // On the south wall, 2 m along.
        assert_eq!(plan.hit_test(Pt::new(2000.0, 4.0), 20.0).as_deref(), Some("walls"));
        // Near the door swing arc at its 45-degree point.
        let a = 135.0_f64.to_radians();
        let on_arc = Pt::new(3000.0 + 900.0 * a.cos(), 900.0 + 900.0 * a.sin());
        assert_eq!(plan.hit_test(on_arc, 5.0).as_deref(), Some("door-swing"));
        // Inside the column ring (not within tolerance of the stroke).
        assert_eq!(plan.hit_test(Pt::new(6400.0, 2500.0), 20.0), None);
        // On the column ring.
        assert_eq!(plan.hit_test(Pt::new(6850.0, 2500.0), 20.0).as_deref(), Some("column-1"));
        // Empty space far outside.
        assert_eq!(plan.hit_test(Pt::new(1000.0, 1500.0), 20.0), None);
    }

    #[test]
    fn proposed_ghost_wins_a_pick_because_it_is_drawn_last() {
        let plan = Plan::sample();
        assert_eq!(plan.hit_test(Pt::new(9200.0, 2500.0), 5.0).as_deref(), Some("proposed-screen"));
    }

    #[test]
    fn arc_hit_test_respects_the_sweep() {
        let plan = Plan::sample();
        // The same circle's 315-degree point is outside the 90..180 degree sweep.
        let a = 315.0_f64.to_radians();
        let off_arc = Pt::new(3000.0 + 900.0 * a.cos(), 900.0 + 900.0 * a.sin());
        assert_ne!(plan.hit_test(off_arc, 5.0).as_deref(), Some("door-swing"));
    }

    #[test]
    fn commands_append_entities_with_stable_ids() {
        let mut plan = Plan::sample();
        let id = plan.add_line(Pt::new(100.0, 100.0), Pt::new(400.0, 100.0));
        assert_eq!(id, "line-1");
        assert_eq!(plan.hit_test(Pt::new(250.0, 101.0), 5.0).as_deref(), Some("line-1"));
        let id = plan.add_circle(Pt::new(1000.0, 1000.0), 200.0);
        assert_eq!(id, "circle-1");
        assert_eq!(plan.hit_test(Pt::new(1200.0, 1000.0), 5.0).as_deref(), Some("circle-1"));
    }
}
