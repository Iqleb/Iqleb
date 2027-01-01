use crate::read::geodata::model::Position;

type Ring = Vec<Position>;

const SAME_SIZE: f64 = 1e-9;
const FREE_STEPS: usize = 1 << 24;
const STEPS_PER_POINT: usize = 1024;

struct Edge {
    from: (f64, f64),
    to: (f64, f64),
}

impl Edge {
    fn low(&self) -> f64 {
        self.from.1.min(self.to.1)
    }

    fn high(&self) -> f64 {
        self.from.1.max(self.to.1)
    }

    fn x_at(&self, y: f64) -> f64 {
        let share = (y - self.from.1) / (self.to.1 - self.from.1);
        self.from.0 + share * (self.to.0 - self.from.0)
    }
}

fn edges(points: &[Position]) -> impl Iterator<Item = Edge> + '_ {
    points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .filter(|(from, to)| from.y != to.y)
        .map(|(from, to)| Edge {
            from: (from.x, from.y),
            to: (to.x, to.y),
        })
}

fn twice_signed_area(ring: &[Position]) -> f64 {
    let Some(origin) = ring.first() else {
        return 0.0;
    };
    ring.iter()
        .zip(ring.iter().cycle().skip(1))
        .map(|(a, b)| (a.x - origin.x) * (b.y - origin.y) - (b.x - origin.x) * (a.y - origin.y))
        .sum()
}

fn inner_point(ring: &[Position]) -> (f64, f64) {
    let low = ring.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
    let high = ring.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max);
    let y = low + (high - low) / 2.0;
    let mut crossings: Vec<f64> = edges(ring)
        .filter(|edge| edge.low() <= y && y < edge.high())
        .map(|edge| edge.x_at(y))
        .collect();
    crossings.sort_unstable_by(f64::total_cmp);
    let widest = crossings
        .as_chunks::<2>()
        .0
        .iter()
        .max_by(|a, b| (a[1] - a[0]).total_cmp(&(b[1] - b[0])));
    match widest {
        Some(pair) => (pair[0] + (pair[1] - pair[0]) / 2.0, y),
        None => (ring[0].x, ring[0].y),
    }
}

struct Outer {
    ring: usize,
    high: f64,
    waiting: Vec<Edge>,
    active: Vec<Edge>,
}

impl Outer {
    fn new(ring: usize, points: &[Position]) -> Self {
        let mut waiting: Vec<Edge> = edges(points).collect();
        waiting.sort_unstable_by(|a, b| b.low().total_cmp(&a.low()));
        Self {
            ring,
            high: waiting
                .iter()
                .map(Edge::high)
                .fold(f64::NEG_INFINITY, f64::max),
            waiting,
            active: Vec::new(),
        }
    }

    fn contains(&mut self, (x, y): (f64, f64), steps: &mut usize) -> bool {
        while let Some(edge) = self.waiting.pop_if(|edge| edge.low() <= y) {
            self.active.push(edge);
        }
        *steps = steps.saturating_sub(self.active.len() + 1);
        self.active.retain(|edge| y < edge.high());
        let right = self.active.iter().filter(|edge| edge.x_at(y) > x);
        right.count() % 2 == 1
    }
}

struct ByColumn {
    columns: Vec<f64>,
    outers: Vec<Vec<u32>>,
}

impl ByColumn {
    fn new(mut columns: Vec<f64>) -> Self {
        columns.sort_unstable_by(f64::total_cmp);
        let outers = columns.iter().chain(&columns).map(|_| Vec::new()).collect();
        Self { columns, outers }
    }

    fn insert(&mut self, outer: u32, points: &[Position]) {
        let left = points.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
        let right = points.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max);
        let count = self.columns.len();
        let mut low = count + self.columns.partition_point(|x| *x < left);
        let mut high = count + self.columns.partition_point(|x| *x <= right);
        while low < high {
            if low % 2 == 1 {
                self.outers[low].push(outer);
                low += 1;
            }
            if high % 2 == 1 {
                high -= 1;
                self.outers[high].push(outer);
            }
            low /= 2;
            high /= 2;
        }
    }

    fn containing(
        &mut self,
        (x, y): (f64, f64),
        outers: &mut [Outer],
        steps: &mut usize,
    ) -> Vec<usize> {
        let mut found = Vec::new();
        let mut node = self.columns.len() + self.columns.partition_point(|at| *at < x);
        while node > 0 && *steps > 0 {
            self.outers[node].retain(|at| {
                let outer = &mut outers[*at as usize];
                if *steps > 0 && outer.contains((x, y), steps) {
                    found.push(outer.ring);
                }
                y < outer.high
            });
            node /= 2;
        }
        found
    }
}

fn outer_rings(rings: &[Ring], areas: &[f64]) -> Result<Vec<Option<usize>>, String> {
    let mut owners: Vec<Option<usize>> = rings.iter().map(|_| None).collect();
    let mut holes = Vec::new();
    for (at, ring) in rings.iter().enumerate() {
        if areas[at] > 0.0 {
            holes.push((inner_point(ring), at));
        }
    }
    if holes.is_empty() || holes.len() == rings.len() {
        return Ok(owners);
    }
    holes.sort_unstable_by(|((_, a), _), ((_, b), _)| a.total_cmp(b));
    let mut by_column = ByColumn::new(holes.iter().map(|((x, _), _)| *x).collect());
    let mut waiting: Vec<(f64, usize)> = rings
        .iter()
        .enumerate()
        .filter(|(at, _)| areas[*at] <= 0.0)
        .map(|(at, ring)| (ring.iter().map(|p| p.y).fold(f64::INFINITY, f64::min), at))
        .collect();
    waiting.sort_unstable_by(|(a, _), (b, _)| b.total_cmp(a));
    let points: usize = rings.iter().map(Vec::len).sum();
    let mut steps = FREE_STEPS + STEPS_PER_POINT * points;
    let mut outers = Vec::new();
    for (point, hole) in holes {
        while let Some((_, ring)) = waiting.pop_if(|(low, _)| *low <= point.1) {
            by_column.insert(outers.len() as u32, &rings[ring]);
            outers.push(Outer::new(ring, &rings[ring]));
        }
        let size = |ring: usize| areas[ring].abs() / areas[hole];
        owners[hole] = by_column
            .containing(point, &mut outers, &mut steps)
            .into_iter()
            .filter(|ring| size(*ring) > 1.0 - SAME_SIZE)
            .min_by(|a, b| {
                let filled = |ring: usize| size(ring) < 1.0 + SAME_SIZE;
                filled(*a)
                    .cmp(&filled(*b))
                    .then(size(*a).total_cmp(&size(*b)))
                    .then(a.cmp(b))
            });
        if steps == 0 {
            return Err(format!(
                "sorting its {} rings into polygons takes too many steps",
                rings.len()
            ));
        }
    }
    Ok(owners)
}

pub(super) fn polygons(rings: Vec<Ring>) -> Result<(Vec<Vec<Ring>>, u64), String> {
    let areas: Vec<f64> = rings.iter().map(|ring| twice_signed_area(ring)).collect();
    let owners = outer_rings(&rings, &areas)?;
    let mut polygons: Vec<Vec<Ring>> = Vec::new();
    let mut places: Vec<usize> = rings.iter().map(|_| 0).collect();
    let mut holes = Vec::new();
    let mut orphans = 0;
    for (at, ring) in rings.into_iter().enumerate() {
        if let Some(owner) = owners[at] {
            holes.push((owner, ring));
        } else {
            orphans += u64::from(areas[at] > 0.0);
            places[at] = polygons.len();
            polygons.push(vec![ring]);
        }
    }
    for (owner, ring) in holes {
        polygons[places[owner]].push(ring);
    }
    Ok((polygons, orphans))
}
