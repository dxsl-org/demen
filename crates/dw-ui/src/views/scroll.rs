//! Programmatic vertical `AnchoredScrollArea` and `BlockAnchor` widgets implementing `lipos::node::Node`
//! so clicking an Outline item or stepping Search matches scrolls the editorial page smoothly to that block.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use lipos::event::Event;
use lipos::layout::{Constraints, Point, Rect, Size, UNBOUNDED};
use lipos::node::{DirtyRegion, EventCx, IntoNode, LayoutCx, Measure, Node, RenderCtx};
use lipos::render::{FontContext, Paint, Radii};
use lipos::signal::{Signal, SubscriptionHandle};

struct AlwaysRelayout;

impl Measure for AlwaysRelayout {
    fn changed(&self, _font: &mut FontContext) -> bool {
        true
    }
}

const SCROLL_LINE_PX: f32 = 36.0;
const SCROLLBAR_W: f32 = 7.0;

/// Shared map from `block_index` to its latest screen-space `(top_y, height)`.
pub type BlockAnchors = Rc<RefCell<HashMap<usize, (f32, f32)>>>;

/// Wraps a single document block and records its vertical screen bounds in [`BlockAnchors`].
pub struct BlockAnchor {
    block_index: usize,
    anchors: BlockAnchors,
    child: Box<dyn Node>,
}

impl BlockAnchor {
    pub fn new(block_index: usize, anchors: BlockAnchors, child: impl IntoNode) -> Self {
        Self {
            block_index,
            anchors,
            child: child.into_node(),
        }
    }
}

impl Node for BlockAnchor {
    fn layout(&mut self, constraints: Constraints, cx: &mut LayoutCx<'_>) -> Size {
        let size = self.child.layout(constraints, cx);
        let b = self.child.bounds();
        self.anchors
            .borrow_mut()
            .insert(self.block_index, (b.y, b.h));
        size
    }

    fn measure(&mut self, constraints: Constraints, cx: &mut LayoutCx<'_>) -> Size {
        self.child.measure(constraints, cx)
    }

    fn bounds(&self) -> Rect {
        self.child.bounds()
    }

    fn translate(&mut self, d: Point) -> bool {
        let moved = self.child.translate(d);
        if moved {
            let b = self.child.bounds();
            self.anchors
                .borrow_mut()
                .insert(self.block_index, (b.y, b.h));
        }
        moved
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        self.child.paint(cx);
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        self.child.event(event, cx)
    }

    fn child_count(&self) -> usize {
        1
    }

    fn child(&self, index: usize) -> Option<&dyn Node> {
        (index == 0).then_some(&*self.child)
    }

    fn child_mut(&mut self, index: usize) -> Option<&mut dyn Node> {
        (index == 0).then_some(&mut *self.child)
    }
}

/// Vertical scrollable viewport supporting mouse-wheel scrolling and programmatic jump-to-block.
pub struct AnchoredScrollArea {
    child: Box<dyn Node>,
    anchors: BlockAnchors,
    scroll_req: Signal<Option<(usize, u64)>>,
    scroll_offset_out: Rc<Cell<f32>>,
    scroll_y: Cell<f32>,
    content_height: Cell<f32>,
    bounds_cache: Cell<Rect>,
    last_constraints: Cell<Option<Constraints>>,
    laid_scroll_y: Cell<f32>,
    scrolled: Cell<bool>,
    last_seen_nonce: Cell<u64>,
}

impl AnchoredScrollArea {
    pub fn new(
        child: impl IntoNode,
        anchors: BlockAnchors,
        scroll_req: Signal<Option<(usize, u64)>>,
        scroll_offset_out: Rc<Cell<f32>>,
    ) -> Self {
        let initial = scroll_offset_out.get().max(0.0);
        Self {
            child: child.into_node(),
            anchors,
            scroll_req,
            scroll_offset_out,
            scroll_y: Cell::new(initial),
            content_height: Cell::new(0.0),
            bounds_cache: Cell::new(Rect::ZERO),
            last_constraints: Cell::new(None),
            laid_scroll_y: Cell::new(initial),
            scrolled: Cell::new(false),
            last_seen_nonce: Cell::new(0),
        }
    }

    fn max_scroll(&self) -> f32 {
        (self.content_height.get() - self.bounds_cache.get().h).max(0.0)
    }

    fn set_scroll_y(&self, value: f32) {
        let clamped = value.clamp(0.0, self.max_scroll());
        self.scroll_y.set(clamped);
        self.scroll_offset_out.set(clamped);
    }

    fn layout_child(&mut self, origin: Point, max_w: f32, cx: &mut LayoutCx<'_>) -> Size {
        let y = self.scroll_y.get();
        self.laid_scroll_y.set(y);
        self.child.layout(
            Constraints::new(
                Point::new(origin.x, origin.y - y),
                Size::new(max_w, UNBOUNDED),
            ),
            cx,
        )
    }
}

impl Node for AnchoredScrollArea {
    fn layout(&mut self, constraints: Constraints, cx: &mut LayoutCx<'_>) -> Size {
        self.last_constraints.set(Some(constraints));
        self.scrolled.set(false);
        let content_w = (constraints.max.w - SCROLLBAR_W).max(0.0);
        let mut content = self.layout_child(constraints.origin, content_w, cx);
        let size = constraints.constrain(Size {
            w: constraints.fill_w(content.w + SCROLLBAR_W),
            h: constraints.fill_h(content.h),
        });
        let viewport = Rect::from_origin_size(constraints.origin, size);
        self.bounds_cache.set(viewport);
        self.content_height.set(content.h);

        let max_s = (content.h - viewport.h).max(0.0);
        let mut target_scroll = self.scroll_y.get().clamp(0.0, max_s);

        // Process any new programmatic scroll-to-block request
        if let Some((block_idx, nonce)) = *self.scroll_req.get()
            && nonce != self.last_seen_nonce.get()
        {
            self.last_seen_nonce.set(nonce);
            if let Some(&(block_y, _block_h)) = self.anchors.borrow().get(&block_idx) {
                let content_origin_y = constraints.origin.y - self.scroll_y.get();
                let rel_y = block_y - content_origin_y;
                target_scroll = (rel_y - 24.0).clamp(0.0, max_s);
            }
        }

        if (target_scroll - self.scroll_y.get()).abs() > 0.5 {
            self.scroll_y.set(target_scroll);
            self.scroll_offset_out.set(target_scroll);
            content = self.layout_child(constraints.origin, content_w, cx);
            self.content_height.set(content.h);
        } else {
            self.scroll_offset_out.set(self.scroll_y.get());
        }

        size
    }

    fn measure(&mut self, constraints: Constraints, cx: &mut LayoutCx<'_>) -> Size {
        let content_w = (constraints.max.w - SCROLLBAR_W).max(0.0);
        let content = self.child.measure(
            Constraints::new(constraints.origin, Size::new(content_w, UNBOUNDED)),
            cx,
        );
        constraints.constrain(Size {
            w: constraints.fill_w(content.w + SCROLLBAR_W),
            h: constraints.fill_h(content.h),
        })
    }

    fn layout_in_place(&mut self, cx: &mut LayoutCx<'_>) -> bool {
        let Some(constraints) = self.last_constraints.get().filter(|_| self.scrolled.get()) else {
            return false;
        };
        let was = self.laid_scroll_y.get();
        let now = self.scroll_y.get();
        self.scrolled.set(false);
        if self.child.translate(Point::new(0.0, was - now)) {
            self.laid_scroll_y.set(now);
        } else {
            let content_w = (constraints.max.w - SCROLLBAR_W).max(0.0);
            let content = self.layout_child(constraints.origin, content_w, cx);
            self.content_height.set(content.h);
        }
        true
    }

    fn bounds(&self) -> Rect {
        self.bounds_cache.get()
    }

    fn translate(&mut self, d: Point) -> bool {
        self.bounds_cache
            .set(self.bounds_cache.get().offset(d.x, d.y));
        self.child.translate(d)
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let b = self.bounds_cache.get();
        cx.canvas.push_clip(b, Radii::ZERO);
        self.child.paint(cx);
        cx.canvas.pop_clip();

        let content_h = self.content_height.get();
        if content_h > b.h && b.h > 8.0 {
            let max_s = (content_h - b.h).max(1.0);
            let thumb_h = ((b.h / content_h) * b.h).clamp(24.0, b.h);
            let thumb_y = b.y + (self.scroll_y.get() / max_s) * (b.h - thumb_h);
            let thumb = Rect::new(
                b.x + b.w - SCROLLBAR_W + 1.0,
                thumb_y.clamp(b.y, b.y + b.h - thumb_h),
                SCROLLBAR_W - 2.0,
                thumb_h,
            );
            let color = cx.theme.text_secondary().with_alpha(128);
            cx.canvas
                .fill_round_rect(thumb, Radii::all(2.5), &Paint::from(color));
        }
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        let b = self.bounds_cache.get();
        if let Event::Scroll {
            pos,
            delta_x,
            delta_y,
            unit,
        } = event
            && b.contains(*pos)
        {
            if *delta_x != 0.0 {
                let mut only_x = event.clone();
                if let Event::Scroll { delta_y: dy, .. } = &mut only_x {
                    *dy = 0.0;
                }
                let _ = self.child.event(&only_x, cx);
            }
            let dy_px = unit.to_pixels(*delta_y, SCROLL_LINE_PX);
            let old = self.scroll_y.get();
            let next = (old - dy_px).clamp(0.0, self.max_scroll());
            if (next - old).abs() > 0.01 {
                self.set_scroll_y(next);
                self.scrolled.set(true);
                cx.relayout_in_place();
                cx.repaint(b);
            }
            return true;
        }
        self.child.event(event, cx)
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let b = self.bounds_cache.get();
        let probe: Rc<dyn Measure> = Rc::new(AlwaysRelayout);
        vec![self.scroll_req.subscribe(move || {
            region.borrow_mut().mark_measure(b, Rc::clone(&probe));
        })]
    }

    fn child_count(&self) -> usize {
        1
    }

    fn child(&self, index: usize) -> Option<&dyn Node> {
        (index == 0).then_some(&*self.child)
    }

    fn child_mut(&mut self, index: usize) -> Option<&mut dyn Node> {
        (index == 0).then_some(&mut *self.child)
    }
}
