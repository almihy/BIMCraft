//! What picks in a mesh ([`Bvh`]), put together from one hierarchy for each element: after an edit only those over triangles that
//! came out otherwise are made again. Whether they did is told by the triangles, never by the element: a wall changes with its
//! neighbour, its roof or its level while its own record stays the same.

use std::collections::HashMap;
use std::sync::Arc;

use super::{Bvh, Mesh, Node, bounds};
use crate::model::Id;
use crate::view3d::P3;

/// The hierarchy over the triangles an element draws of its own (those seen through apart): kept from mesh to mesh while the
/// element's are the same.
pub(super) struct Tree {
    /// Its triangles, by place in [`Mesh::tris`].
    at: std::ops::Range<usize>,
    over: Arc<Bvh>,
}

impl Mesh {
    /// Each element's own hierarchy, those of `before` kept where its triangles are the same, and the one over all of them.
    /// False when `cancelled`.
    pub(super) fn plant(&self, before: Option<&Mesh>, cancelled: &dyn Fn() -> bool) -> bool {
        let kept: HashMap<(Id, bool), (&Mesh, &Tree)> = before
            .and_then(|m| Some(m.trees.get()?.iter().filter_map(move |t| m.tris.get(t.at.start).map(|first| ((first.hit.id, first.clear), (m, t))))))
            .into_iter()
            .flatten()
            .collect();
        let mut trees: Vec<Tree> = Vec::new();
        let mut start = 0;
        while let Some(first) = self.tris.get(start) {
            let key = (first.hit.id, first.clear);
            let own = self.tris.get(start..).unwrap_or_default();
            let own = own.get(..own.iter().take_while(|t| (t.hit.id, t.clear) == key).count()).unwrap_or_default();
            let same = |(m, tree): &&(&Mesh, &Tree)| {
                m.tris.get(tree.at.clone()).is_some_and(|was| was.len() == own.len() && was.iter().zip(own).all(|(a, b)| a.p == b.p))
            };
            let over = match kept.get(&key).filter(same) {
                Some((_, tree)) => Arc::clone(&tree.over),
                None => {
                    let boxes: Vec<_> = own.iter().map(|t| bounds(t.p.iter()).unwrap_or_default()).collect();
                    let Some(made) = Bvh::over(&boxes, cancelled) else { return false };
                    Arc::new(made)
                }
            };
            trees.push(Tree { at: start..start + own.len(), over });
            start += own.len();
        }
        let Some(whole) = Bvh::joined(&trees, &self.boxes(), self.tris.len(), cancelled) else { return false };
        let _ = self.bvh.set(whole);
        let _ = self.trees.set(trees);
        true
    }

    /// How many of its elements' hierarchies are those of `before`, and how many there are.
    #[doc(hidden)]
    pub fn trees_of(&self, before: &Mesh) -> (usize, usize) {
        let was: Vec<&Tree> = before.trees.get().into_iter().flatten().collect();
        let own = self.trees.get().map(Vec::as_slice).unwrap_or_default();
        (own.iter().filter(|t| was.iter().any(|w| Arc::ptr_eq(&w.over, &t.over))).count(), own.len())
    }
}

impl Bvh {
    /// One hierarchy over `trees`, each over its own run of the first `own` items, and over `rest`, the items after those.
    fn joined(trees: &[Tree], rest: &[(P3, P3)], own: usize, cancelled: &dyn Fn() -> bool) -> Option<Bvh> {
        let of_tree = |t: &Tree| t.over.nodes.first().map(|n| (n.lo, n.hi)).unwrap_or_default();
        let boxes: Vec<(P3, P3)> = trees.iter().map(of_tree).chain(rest.iter().copied()).collect();
        let mut out = Bvh { nodes: Vec::new(), order: Vec::with_capacity(own + rest.len()) };
        let mut items: Vec<usize> = (0..boxes.len()).collect();
        if !items.is_empty() {
            out.join(trees, &boxes, own, &mut items, cancelled)?;
        }
        Some(out)
    }

    /// The node for `items` of `boxes`, which are `trees` and then what else there is: one tree's own nodes, a leaf of a few others,
    /// or two halves, split as [`build`](Self::build) splits.
    fn join(&mut self, trees: &[Tree], boxes: &[(P3, P3)], own: usize, items: &mut [usize], cancelled: &dyn Fn() -> bool) -> Option<usize> {
        if cancelled() {
            return None;
        }
        let (id, first) = (self.nodes.len(), self.order.len());
        if let [one] = items
            && let Some(tree) = trees.get(*one)
        {
            self.order.extend(tree.over.order.iter().map(|i| tree.at.start + i));
            self.nodes.extend(tree.over.nodes.iter().map(|n| Node { first: first + n.first, children: n.children.map(|c| c.map(|k| id + k)), ..*n }));
            return Some(id);
        }
        let (lo, hi) = bounds(items.iter().filter_map(|&i| boxes.get(i)).flat_map(|(lo, hi)| [lo, hi])).unwrap_or(([0.0; 3], [0.0; 3]));
        self.nodes.push(Node { lo, hi, first, count: items.len(), children: None });
        if items.len() <= 8 && items.iter().all(|i| *i >= trees.len()) {
            self.order.extend(items.iter().map(|i| own + i - trees.len()));
            return Some(id);
        }
        let axis = (0..3).max_by(|&a, &b| (hi[a] - lo[a]).total_cmp(&(hi[b] - lo[b]))).unwrap_or(0);
        let centre = |i: usize| boxes.get(i).map_or(0.0, |(lo, hi)| lo[axis] + hi[axis]);
        let half = items.len() / 2;
        items.select_nth_unstable_by(half, |&a, &b| centre(a).total_cmp(&centre(b)).then(a.cmp(&b)));
        let (left, right) = items.split_at_mut(half);
        let children = [self.join(trees, boxes, own, left, cancelled)?, self.join(trees, boxes, own, right, cancelled)?];
        if let Some(node) = self.nodes.get_mut(id) {
            node.children = Some(children);
        }
        Some(id)
    }
}
