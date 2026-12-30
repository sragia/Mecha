//! The points of a Path animation, in the order in which it takes them.
//!
//! Measured in 12.2.0.71601 with `/pathcard` and `/pathcard 2`. The client does not sort points by
//! their orders, and it changes orders. The rules here were fitted to those 21 answers, which are
//! in `tests/path_control_point.rs`. INFERRED: that they hold for other orders too.

/// The order of a first point that gets none. No point is added behind it.
const LAST_ORDER: u32 = 99;

#[derive(Debug, Clone)]
pub struct ControlPointState {
    pub frame_id: u64,
    pub order: u32,
    pub offset: [f64; 2],
}

#[derive(Debug, Clone, Default)]
pub struct ControlPoints {
    way: Vec<ControlPointState>,
    /// Points that found no place. They exist, but the way does not lead to them.
    left_out: Vec<ControlPointState>,
    /// Whether a new point was refused the order it asked for, or asked for none.
    renumbered: bool,
}

impl ControlPoints {
    pub fn on_the_way(&self) -> &[ControlPointState] {
        &self.way
    }

    pub fn get(&self, frame_id: u64) -> Option<&ControlPointState> {
        let mut all = self.way.iter().chain(&self.left_out);
        all.find(|point| point.frame_id == frame_id)
    }

    pub fn get_mut(&mut self, frame_id: u64) -> Option<&mut ControlPointState> {
        let mut all = self.way.iter_mut().chain(&mut self.left_out);
        all.find(|point| point.frame_id == frame_id)
    }

    /// `CreateControlPoint`. An order that is taken, or lower than the first, counts as none, and
    /// the point goes to the end. With another order the third point and those after it go to the
    /// front, unless one before them was renumbered.
    pub fn create(&mut self, frame_id: u64, order: Option<u32>) {
        let point = |order| ControlPointState {
            frame_id,
            order,
            offset: [0.0; 2],
        };
        let Some(first) = self.way.first().map(|first| first.order) else {
            self.way.push(point(order.unwrap_or(LAST_ORDER)));
            return;
        };
        match order.filter(|order| *order >= first && self.position(*order).is_none()) {
            Some(order) if self.way.len() == 1 || self.renumbered => self.way.push(point(order)),
            Some(order) => self.way.insert(0, point(order)),
            None => {
                self.renumbered = true;
                if let Err(point) = self.append(point(LAST_ORDER)) {
                    self.left_out.push(point);
                }
            }
        }
    }

    /// `SetOrder` of a point. It takes the place of the one that has the order, which moves back
    /// with those behind it. An order lower than the first goes to the end, if there is room.
    pub fn set_order(&mut self, frame_id: u64, order: u32) {
        let Some(mut point) = self.take(frame_id, order) else {
            return;
        };
        let first = self.way.first().map(|first| first.order);
        if first.is_some_and(|first| order < first) {
            if let Err(mut point) = self.append(point) {
                point.order = order;
                self.way.insert(0, point);
            }
            return;
        }
        point.order = order;
        let behind = |other: &ControlPointState| other.order > order;
        let place = self
            .position(order)
            .or_else(|| self.way.iter().position(behind))
            .unwrap_or(self.way.len());
        self.way.insert(place, point);
        for index in place + 1..self.way.len() {
            let least = self.way[index - 1].order.saturating_add(1);
            self.way[index].order = self.way[index].order.max(least);
        }
    }

    /// Take a point out to give it another order. Those behind it close the gap.
    fn take(&mut self, frame_id: u64, order: u32) -> Option<ControlPointState> {
        let is_it = |point: &ControlPointState| point.frame_id == frame_id;
        if let Some(index) = self.left_out.iter().position(is_it) {
            return Some(self.left_out.remove(index));
        }
        let index = self.way.iter().position(is_it)?;
        if self.way[index].order == order {
            return None;
        }
        let point = self.way.remove(index);
        for behind in &mut self.way[index..] {
            behind.order = behind.order.saturating_sub(1);
        }
        Some(point)
    }

    fn append(&mut self, mut point: ControlPointState) -> Result<(), ControlPointState> {
        let next = self
            .way
            .last()
            .map_or(0, |last| last.order.saturating_add(1));
        if next > LAST_ORDER {
            return Err(point);
        }
        point.order = next;
        self.way.push(point);
        Ok(())
    }

    fn position(&self, order: u32) -> Option<usize> {
        self.way.iter().position(|point| point.order == order)
    }
}
