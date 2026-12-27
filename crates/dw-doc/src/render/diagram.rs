//! Pure-Rust SVG diagram renderer (`flowchart`, `sequence`, `timeline`, `mindmap`).
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write;

use crate::DocError;
use crate::ast::DiagramBlock;
use crate::render::{RenderTheme, RenderedVisual, truncate_chars as truncate_words, xml_esc};

/// Renders a [`DiagramBlock`] into a structured vector [`RenderedVisual`].
pub fn render_diagram(
    diagram: &DiagramBlock,
    theme: &RenderTheme,
) -> Result<RenderedVisual, DocError> {
    match diagram.diagram_type.trim().to_ascii_lowercase().as_str() {
        "" | "flowchart" | "flow" => render_flowchart(diagram, theme),
        "sequence" | "seq" => render_sequence(diagram, theme),
        "timeline" => render_timeline(diagram, theme),
        "mindmap" => render_mindmap(diagram, theme),
        other => Err(DocError::Render(format!(
            "unsupported diagram type `{other}`"
        ))),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NodeShape {
    Rect,
    Rounded,
    Diamond,
    Circle,
}

#[derive(Debug, Clone)]
struct FlowNode {
    id: String,
    label: String,
    shape: NodeShape,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EdgeStyle {
    Solid,
    Dashed,
    Thick,
}

#[derive(Debug, Clone)]
struct FlowEdge {
    from: String,
    to: String,
    label: Option<String>,
    style: EdgeStyle,
}

fn render_flowchart(
    diagram: &DiagramBlock,
    theme: &RenderTheme,
) -> Result<RenderedVisual, DocError> {
    let mut horizontal = true;
    let mut nodes: BTreeMap<String, FlowNode> = BTreeMap::new();
    let mut node_order: Vec<String> = Vec::new();
    let mut edges: Vec<FlowEdge> = Vec::new();

    for raw in diagram.body.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with("%%") || line.starts_with('#') {
            continue;
        }
        let lower = line.to_ascii_lowercase();
        if lower.starts_with("flowchart ")
            || lower.starts_with("graph ")
            || lower.starts_with("direction:")
        {
            if lower.contains("td") || lower.contains("tb") {
                horizontal = false;
            } else if lower.contains("lr") {
                horizontal = true;
            }
            continue;
        }

        if let Some((left_part, style, label, right_part)) = split_flow_edge(line) {
            let from_node = parse_flow_node(left_part);
            let to_node = parse_flow_node(right_part);
            let from_id = from_node.id.clone();
            let to_id = to_node.id.clone();
            upsert_flow_node(&mut nodes, &mut node_order, from_node);
            upsert_flow_node(&mut nodes, &mut node_order, to_node);
            edges.push(FlowEdge {
                from: from_id,
                to: to_id,
                label,
                style,
            });
        } else {
            let node = parse_flow_node(line);
            if !node.id.is_empty() {
                upsert_flow_node(&mut nodes, &mut node_order, node);
            }
        }
    }

    if nodes.is_empty() {
        return Err(DocError::Render(format!(
            "flowchart `{}` contains no nodes",
            diagram.id
        )));
    }

    let layers = assign_layers_cycle_safe(&node_order, &edges);
    let max_layer = layers.values().copied().max().unwrap_or(0);
    let mut by_layer: Vec<Vec<String>> = vec![Vec::new(); max_layer + 1];
    for id in &node_order {
        let l = layers.get(id).copied().unwrap_or(0);
        by_layer[l].push(id.clone());
    }
    let max_lane = by_layer.iter().map(Vec::len).max().unwrap_or(1).max(1);

    let title_h = if diagram.title.is_some() { 48.0 } else { 20.0 };
    let pad = 28.0f64;
    let node_w = 136.0f64;
    let node_h = 48.0f64;
    let gap_main = 68.0f64;
    let gap_cross = 34.0f64;

    let (width, height) = if horizontal {
        let w = pad * 2.0 + (max_layer + 1) as f64 * node_w + max_layer as f64 * gap_main;
        let h = title_h
            + pad
            + max_lane as f64 * node_h
            + (max_lane.saturating_sub(1)) as f64 * gap_cross
            + 20.0;
        (w.max(360.0) as f32, h.max(200.0) as f32)
    } else {
        let w =
            pad * 2.0 + max_lane as f64 * node_w + (max_lane.saturating_sub(1)) as f64 * gap_cross;
        let h =
            title_h + pad + (max_layer + 1) as f64 * node_h + max_layer as f64 * gap_main + 20.0;
        (w.max(360.0) as f32, h.max(240.0) as f32)
    };

    let mut pos: HashMap<String, (f64, f64)> = HashMap::new();
    for (li, lane_nodes) in by_layer.iter().enumerate() {
        let lane_len = lane_nodes.len().max(1);
        for (idx, id) in lane_nodes.iter().enumerate() {
            let (cx, cy) = if horizontal {
                let total_h = lane_len as f64 * node_h + (lane_len - 1) as f64 * gap_cross;
                let start_y = title_h + (height as f64 - title_h - total_h) * 0.5;
                let x = pad + li as f64 * (node_w + gap_main) + node_w * 0.5;
                let y = start_y + idx as f64 * (node_h + gap_cross) + node_h * 0.5;
                (x, y)
            } else {
                let total_w = lane_len as f64 * node_w + (lane_len - 1) as f64 * gap_cross;
                let start_x = (width as f64 - total_w) * 0.5;
                let x = start_x + idx as f64 * (node_w + gap_cross) + node_w * 0.5;
                let y = title_h + 12.0 + li as f64 * (node_h + gap_main) + node_h * 0.5;
                (x, y)
            };
            pos.insert(id.clone(), (cx, cy));
        }
    }

    let mut svg = start_diagram_svg(width, height, diagram.title.as_deref(), theme);
    let _ = writeln!(
        svg,
        "  <defs><marker id=\"flow-arrow\" viewBox=\"0 0 10 10\" refX=\"9\" refY=\"5\" markerWidth=\"7\" markerHeight=\"7\" orient=\"auto-start-reverse\"><path d=\"M 0 1 L 10 5 L 0 9 z\" fill=\"{}\"/></marker></defs>",
        xml_esc(&theme.axis)
    );

    for edge in &edges {
        let Some(&(x1, y1)) = pos.get(&edge.from) else {
            continue;
        };
        let Some(&(x2, y2)) = pos.get(&edge.to) else {
            continue;
        };
        let l1 = layers.get(&edge.from).copied().unwrap_or(0);
        let l2 = layers.get(&edge.to).copied().unwrap_or(0);

        let dash = match edge.style {
            EdgeStyle::Solid => "",
            EdgeStyle::Dashed => " stroke-dasharray=\"5,4\"",
            EdgeStyle::Thick => "",
        };
        let sw = if edge.style == EdgeStyle::Thick {
            "2.8"
        } else {
            "1.6"
        };

        let (sx, sy, ex, ey) = if horizontal {
            if l2 > l1 {
                (x1 + node_w * 0.5, y1, x2 - node_w * 0.5, y2)
            } else {
                (x1, y1 - node_h * 0.5, x2, y2 - node_h * 0.5)
            }
        } else if l2 > l1 {
            (x1, y1 + node_h * 0.5, x2, y2 - node_h * 0.5)
        } else {
            (x1 + node_w * 0.5, y1, x2 + node_w * 0.5, y2)
        };

        let (lx, ly) = if l2 <= l1 {
            let arc = if horizontal { -36.0 } else { 40.0 };
            let (cx1, cy1, cx2, cy2) = if horizontal {
                (sx, sy + arc, ex, ey + arc)
            } else {
                (sx + arc, sy, ex + arc, ey)
            };
            let _ = writeln!(
                svg,
                "  <path d=\"M {sx:.1} {sy:.1} C {cx1:.1} {cy1:.1}, {cx2:.1} {cy2:.1}, {ex:.1} {ey:.1}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{sw}\"{dash} marker-end=\"url(#flow-arrow)\"/>",
                xml_esc(&theme.axis)
            );
            (
                (sx + ex) * 0.5 + if horizontal { 0.0 } else { arc * 0.75 },
                (sy + ey) * 0.5 + if horizontal { arc * 0.75 } else { 0.0 },
            )
        } else {
            let _ = writeln!(
                svg,
                "  <line x1=\"{sx:.1}\" y1=\"{sy:.1}\" x2=\"{ex:.1}\" y2=\"{ey:.1}\" stroke=\"{}\" stroke-width=\"{sw}\"{dash} marker-end=\"url(#flow-arrow)\"/>",
                xml_esc(&theme.axis)
            );
            ((sx + ex) * 0.5, (sy + ey) * 0.5)
        };

        if let Some(lbl) = &edge.label {
            let pill_w = (lbl.chars().count() as f64 * 6.8 + 12.0).max(30.0);
            let _ = writeln!(
                svg,
                "  <rect x=\"{:.1}\" y=\"{:.1}\" width=\"{pill_w:.1}\" height=\"18\" rx=\"4\" fill=\"{}\" stroke=\"{}\" stroke-width=\"0.8\"/>",
                lx - pill_w * 0.5,
                ly - 10.0,
                xml_esc(&theme.surface),
                xml_esc(&theme.grid)
            );
            let _ = writeln!(
                svg,
                "  <text x=\"{lx:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-size=\"10.5\" fill=\"{}\">{}</text>",
                ly + 3.0,
                xml_esc(&theme.text),
                xml_esc(lbl)
            );
        }
    }

    for id in &node_order {
        let Some(node) = nodes.get(id) else { continue };
        let Some(&(cx, cy)) = pos.get(id) else {
            continue;
        };
        let x = cx - node_w * 0.5;
        let y = cy - node_h * 0.5;
        match node.shape {
            NodeShape::Rect => {
                let _ = writeln!(
                    svg,
                    "  <rect x=\"{x:.1}\" y=\"{y:.1}\" width=\"{node_w:.1}\" height=\"{node_h:.1}\" rx=\"4\" fill=\"{}\" stroke=\"{}\" stroke-width=\"1.6\"/>",
                    xml_esc(&theme.bg),
                    xml_esc(&theme.accent)
                );
            }
            NodeShape::Rounded => {
                let _ = writeln!(
                    svg,
                    "  <rect x=\"{x:.1}\" y=\"{y:.1}\" width=\"{node_w:.1}\" height=\"{node_h:.1}\" rx=\"20\" fill=\"{}\" stroke=\"{}\" stroke-width=\"1.6\"/>",
                    xml_esc(&theme.bg),
                    xml_esc(&theme.accent)
                );
            }
            NodeShape::Diamond => {
                let pts = format!(
                    "{cx:.1},{:.1} {:.1},{cy:.1} {cx:.1},{:.1} {:.1},{cy:.1}",
                    cy - node_h * 0.58,
                    cx + node_w * 0.54,
                    cy + node_h * 0.58,
                    cx - node_w * 0.54
                );
                let _ = writeln!(
                    svg,
                    "  <polygon points=\"{pts}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"1.6\"/>",
                    xml_esc(&theme.bg),
                    xml_esc(theme.series_color(1))
                );
            }
            NodeShape::Circle => {
                let r = node_h * 0.56;
                let _ = writeln!(
                    svg,
                    "  <circle cx=\"{cx:.1}\" cy=\"{cy:.1}\" r=\"{r:.1}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"1.6\"/>",
                    xml_esc(&theme.bg),
                    xml_esc(&theme.accent)
                );
            }
        }
        let _ = writeln!(
            svg,
            "  <text x=\"{cx:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-size=\"12\" font-weight=\"500\" fill=\"{}\">{}</text>",
            cy + 4.0,
            xml_esc(&theme.text),
            xml_esc(&truncate_words(&node.label, 18))
        );
    }

    svg.push_str("</svg>\n");
    Ok(RenderedVisual { svg, width, height })
}

fn split_flow_edge(line: &str) -> Option<(&str, EdgeStyle, Option<String>, &str)> {
    for (token, style) in [
        ("-.->", EdgeStyle::Dashed),
        ("==>", EdgeStyle::Thick),
        ("-->", EdgeStyle::Solid),
        ("->", EdgeStyle::Solid),
    ] {
        if let Some(idx) = line.find(token) {
            let left = line[..idx].trim();
            let mut rest = line[idx + token.len()..].trim();
            let mut label = None;
            if let Some(after_bar) = rest.strip_prefix('|')
                && let Some(end_bar) = after_bar.find('|')
            {
                let lbl = after_bar[..end_bar].trim();
                if !lbl.is_empty() {
                    label = Some(lbl.to_owned());
                }
                rest = after_bar[end_bar + 1..].trim();
            }
            if !left.is_empty() && !rest.is_empty() {
                return Some((left, style, label, rest));
            }
        }
    }
    None
}

fn parse_flow_node(raw: &str) -> FlowNode {
    let t = raw.trim();
    if let Some((id, inner)) = split_delimited(t, "((", "))") {
        return FlowNode {
            id,
            label: inner,
            shape: NodeShape::Circle,
        };
    }
    if let Some((id, inner)) = split_delimited(t, "{", "}") {
        return FlowNode {
            id,
            label: inner,
            shape: NodeShape::Diamond,
        };
    }
    if let Some((id, inner)) = split_delimited(t, "(", ")") {
        return FlowNode {
            id,
            label: inner,
            shape: NodeShape::Rounded,
        };
    }
    if let Some((id, inner)) = split_delimited(t, "[", "]") {
        return FlowNode {
            id,
            label: inner,
            shape: NodeShape::Rect,
        };
    }
    FlowNode {
        id: t.to_owned(),
        label: t.to_owned(),
        shape: NodeShape::Rect,
    }
}

fn split_delimited(raw: &str, open: &str, close: &str) -> Option<(String, String)> {
    let o = raw.find(open)?;
    let rest = &raw[o + open.len()..];
    let c = rest.rfind(close)?;
    let id = raw[..o].trim();
    let label = rest[..c].trim();
    if id.is_empty() {
        return None;
    }
    Some((id.to_owned(), label.to_owned()))
}

fn upsert_flow_node(
    map: &mut BTreeMap<String, FlowNode>,
    order: &mut Vec<String>,
    incoming: FlowNode,
) {
    if let Some(existing) = map.get_mut(&incoming.id) {
        if incoming.label != incoming.id {
            existing.label = incoming.label;
            existing.shape = incoming.shape;
        }
    } else {
        order.push(incoming.id.clone());
        map.insert(incoming.id.clone(), incoming);
    }
}

fn assign_layers_cycle_safe(node_order: &[String], edges: &[FlowEdge]) -> HashMap<String, usize> {
    let mut adj: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut in_deg: HashMap<&str, usize> = node_order.iter().map(|id| (id.as_str(), 0)).collect();
    for e in edges {
        adj.entry(e.from.as_str()).or_default().push(e.to.as_str());
        *in_deg.entry(e.to.as_str()).or_insert(0) += 1;
    }

    let mut depth: HashMap<String, usize> = node_order.iter().map(|id| (id.clone(), 0)).collect();
    let mut visited: HashSet<&str> = HashSet::new();
    let mut stack: HashSet<&str> = HashSet::new();

    fn dfs<'a>(
        u: &'a str,
        adj: &HashMap<&'a str, Vec<&'a str>>,
        visited: &mut HashSet<&'a str>,
        stack: &mut HashSet<&'a str>,
        depth: &mut HashMap<String, usize>,
    ) {
        visited.insert(u);
        stack.insert(u);
        let cur_d = depth.get(u).copied().unwrap_or(0);
        if let Some(neighbors) = adj.get(u) {
            for &v in neighbors {
                if stack.contains(v) {
                    continue; // Ignore back-edge so cycles never cause infinite recursion.
                }
                let entry = depth.entry(v.to_owned()).or_insert(0);
                if cur_d + 1 > *entry {
                    *entry = cur_d + 1;
                }
                if !visited.contains(v) {
                    dfs(v, adj, visited, stack, depth);
                }
            }
        }
        stack.remove(u);
    }

    for id in node_order {
        if in_deg.get(id.as_str()).copied().unwrap_or(0) == 0 && !visited.contains(id.as_str()) {
            dfs(id.as_str(), &adj, &mut visited, &mut stack, &mut depth);
        }
    }
    for id in node_order {
        if !visited.contains(id.as_str()) {
            dfs(id.as_str(), &adj, &mut visited, &mut stack, &mut depth);
        }
    }
    depth
}

struct SeqMsg {
    from: String,
    to: String,
    dashed: bool,
    text: String,
}

fn render_sequence(
    diagram: &DiagramBlock,
    theme: &RenderTheme,
) -> Result<RenderedVisual, DocError> {
    let mut participants: Vec<String> = Vec::new();
    let mut aliases: HashMap<String, String> = HashMap::new();
    let mut msgs: Vec<SeqMsg> = Vec::new();

    let ensure_part = |id: &str, participants: &mut Vec<String>| {
        if !participants.iter().any(|p| p == id) {
            participants.push(id.to_owned());
        }
    };

    for raw in diagram.body.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with("%%") || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("participant ") {
            if let Some((id, alias)) = rest.split_once(" as ") {
                let key = id.trim().to_owned();
                ensure_part(&key, &mut participants);
                aliases.insert(key, alias.trim().to_owned());
            } else {
                ensure_part(rest.trim(), &mut participants);
            }
            continue;
        }
        for (arrow, dashed) in [("-->", true), ("->>", false), ("->", false)] {
            if let Some((lhs, rhs)) = line.split_once(arrow) {
                let (to_raw, msg) = rhs.split_once(':').unwrap_or((rhs, ""));
                let from = lhs.trim().to_owned();
                let to = to_raw.trim().to_owned();
                if !from.is_empty() && !to.is_empty() {
                    ensure_part(&from, &mut participants);
                    ensure_part(&to, &mut participants);
                    msgs.push(SeqMsg {
                        from,
                        to,
                        dashed,
                        text: msg.trim().to_owned(),
                    });
                }
                break;
            }
        }
    }

    if participants.is_empty() {
        return Err(DocError::Render(format!(
            "sequence diagram `{}` has no participants",
            diagram.id
        )));
    }

    let col_w = 170.0f64;
    let box_w = 124.0f64;
    let box_h = 34.0f64;
    let top = if diagram.title.is_some() { 54.0 } else { 22.0 };
    let msg_step = 48.0f64;
    let width = ((participants.len() as f64) * col_w + 40.0).max(380.0) as f32;
    let height = (top + box_h + 24.0 + (msgs.len().max(1) as f64) * msg_step + 44.0) as f32;

    let mut x_map: HashMap<String, f64> = HashMap::new();
    for (idx, p) in participants.iter().enumerate() {
        x_map.insert(p.clone(), 20.0 + (idx as f64 + 0.5) * col_w);
    }

    let mut svg = start_diagram_svg(width, height, diagram.title.as_deref(), theme);
    let _ = writeln!(
        svg,
        "  <defs><marker id=\"seq-arrow\" viewBox=\"0 0 10 10\" refX=\"9\" refY=\"5\" markerWidth=\"7\" markerHeight=\"7\" orient=\"auto-start-reverse\"><path d=\"M 0 1 L 10 5 L 0 9 z\" fill=\"{}\"/></marker></defs>",
        xml_esc(&theme.accent)
    );

    let line_top = top + box_h;
    let line_bot = height as f64 - 22.0;
    for p in &participants {
        let cx = x_map[p];
        let label = aliases.get(p).unwrap_or(p);
        let _ = writeln!(
            svg,
            "  <line x1=\"{cx:.1}\" y1=\"{line_top:.1}\" x2=\"{cx:.1}\" y2=\"{line_bot:.1}\" stroke=\"{}\" stroke-dasharray=\"5,4\" stroke-width=\"1.2\"/>",
            xml_esc(&theme.grid)
        );
        let _ = writeln!(
            svg,
            "  <rect x=\"{:.1}\" y=\"{top:.1}\" width=\"{box_w:.1}\" height=\"{box_h:.1}\" rx=\"6\" fill=\"{}\" stroke=\"{}\" stroke-width=\"1.5\"/>",
            cx - box_w * 0.5,
            xml_esc(&theme.bg),
            xml_esc(&theme.accent)
        );
        let _ = writeln!(
            svg,
            "  <text x=\"{cx:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-size=\"12\" font-weight=\"600\" fill=\"{}\">{}</text>",
            top + 21.0,
            xml_esc(&theme.text),
            xml_esc(&truncate_words(label, 16))
        );
    }

    for (idx, m) in msgs.iter().enumerate() {
        let y = line_top + 32.0 + idx as f64 * msg_step;
        let x1 = x_map[&m.from];
        let x2 = x_map[&m.to];
        let dash = if m.dashed {
            " stroke-dasharray=\"5,4\""
        } else {
            ""
        };
        if (x1 - x2).abs() < 1.0 {
            let _ = writeln!(
                svg,
                "  <path d=\"M {x1:.1} {y:.1} C {:.1} {y:.1}, {:.1} {:.1}, {x1:.1} {:.1}\" fill=\"none\" stroke=\"{}\" stroke-width=\"1.6\"{dash} marker-end=\"url(#seq-arrow)\"/>",
                x1 + 36.0,
                x1 + 36.0,
                y + 22.0,
                y + 22.0,
                xml_esc(&theme.accent)
            );
            let _ = writeln!(
                svg,
                "  <text x=\"{:.1}\" y=\"{:.1}\" font-size=\"11\" fill=\"{}\">{}</text>",
                x1 + 42.0,
                y + 14.0,
                xml_esc(&theme.text),
                xml_esc(&m.text)
            );
        } else {
            let _ = writeln!(
                svg,
                "  <line x1=\"{x1:.1}\" y1=\"{y:.1}\" x2=\"{x2:.1}\" y2=\"{y:.1}\" stroke=\"{}\" stroke-width=\"1.6\"{dash} marker-end=\"url(#seq-arrow)\"/>",
                xml_esc(&theme.accent)
            );
            let _ = writeln!(
                svg,
                "  <text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-size=\"11\" fill=\"{}\">{}</text>",
                (x1 + x2) * 0.5,
                y - 7.0,
                xml_esc(&theme.text),
                xml_esc(&m.text)
            );
        }
    }

    svg.push_str("</svg>\n");
    Ok(RenderedVisual { svg, width, height })
}

fn render_timeline(
    diagram: &DiagramBlock,
    theme: &RenderTheme,
) -> Result<RenderedVisual, DocError> {
    let mut items: Vec<(String, String)> = Vec::new();
    for raw in diagram.body.lines() {
        let line = raw.trim().trim_start_matches('-').trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let pair = line.split_once(':').or_else(|| line.split_once('|'));
        match pair {
            Some((k, v)) => items.push((k.trim().to_owned(), v.trim().to_owned())),
            None => items.push((format!("Bước {}", items.len() + 1), line.to_owned())),
        }
    }
    if items.is_empty() {
        return Err(DocError::Render(format!(
            "timeline `{}` has no milestones",
            diagram.id
        )));
    }

    let step_w = 152.0f64;
    let width = ((items.len() as f64) * step_w + 48.0).max(400.0) as f32;
    let height = 220.0f32;
    let track_y = if diagram.title.is_some() { 96.0 } else { 78.0 };
    let first_cx = 24.0 + step_w * 0.5;
    let last_cx = 24.0 + (items.len() as f64 - 0.5) * step_w;

    let mut svg = start_diagram_svg(width, height, diagram.title.as_deref(), theme);
    if items.len() > 1 {
        let _ = writeln!(
            svg,
            "  <line x1=\"{first_cx:.1}\" y1=\"{track_y:.1}\" x2=\"{last_cx:.1}\" y2=\"{track_y:.1}\" stroke=\"{}\" stroke-width=\"3\"/>",
            xml_esc(&theme.grid)
        );
    }

    for (idx, (date, desc)) in items.iter().enumerate() {
        let cx = 24.0 + (idx as f64 + 0.5) * step_w;
        let color = xml_esc(theme.series_color(idx));
        let _ = writeln!(
            svg,
            "  <text x=\"{cx:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-size=\"12\" font-weight=\"600\" fill=\"{}\">{}</text>",
            track_y - 20.0,
            color,
            xml_esc(&truncate_words(date, 16))
        );
        let _ = writeln!(
            svg,
            "  <circle cx=\"{cx:.1}\" cy=\"{track_y:.1}\" r=\"12\" fill=\"{color}\" stroke=\"{}\" stroke-width=\"2\"/>",
            xml_esc(&theme.surface)
        );
        let _ = writeln!(
            svg,
            "  <text x=\"{cx:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-size=\"11\" font-weight=\"600\" fill=\"#FFFFFF\">{}</text>",
            track_y + 4.0,
            idx + 1
        );
        let _ = writeln!(
            svg,
            "  <rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"64\" rx=\"6\" fill=\"{}\" stroke=\"{}\" stroke-width=\"1\"/>",
            cx - (step_w - 16.0) * 0.5,
            track_y + 22.0,
            step_w - 16.0,
            xml_esc(&theme.bg),
            xml_esc(&theme.grid)
        );
        let _ = writeln!(
            svg,
            "  <text x=\"{cx:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-size=\"11\" fill=\"{}\">{}</text>",
            track_y + 58.0,
            xml_esc(&theme.text),
            xml_esc(&truncate_words(desc, 18))
        );
    }

    svg.push_str("</svg>\n");
    Ok(RenderedVisual { svg, width, height })
}

struct MindNode {
    label: String,
    depth: usize,
    children: Vec<usize>,
    x: f64,
    y: f64,
}

fn render_mindmap(diagram: &DiagramBlock, theme: &RenderTheme) -> Result<RenderedVisual, DocError> {
    let mut nodes: Vec<MindNode> = Vec::new();
    let mut stack: Vec<(usize, usize)> = Vec::new(); // (indent, node_idx)

    for raw in diagram.body.lines() {
        let content = raw.trim();
        if content.is_empty() || content.starts_with('#') {
            continue;
        }
        let indent = raw
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .map(|c| if c == '\t' { 2 } else { 1 })
            .sum::<usize>();
        let clean = content.trim_start_matches('-').trim().to_owned();

        while let Some(&(top_indent, _)) = stack.last() {
            if top_indent >= indent {
                stack.pop();
            } else {
                break;
            }
        }
        let depth = stack.len();
        let idx = nodes.len();
        nodes.push(MindNode {
            label: clean,
            depth,
            children: Vec::new(),
            x: 0.0,
            y: 0.0,
        });
        if let Some(&(_, parent_idx)) = stack.last() {
            nodes[parent_idx].children.push(idx);
        }
        stack.push((indent, idx));
    }

    if nodes.is_empty() {
        return Err(DocError::Render(format!(
            "mindmap `{}` is empty",
            diagram.id
        )));
    }

    let max_depth = nodes.iter().map(|n| n.depth).max().unwrap_or(0);
    let col_step = 180.0f64;
    let box_w = 136.0f64;
    let box_h = 34.0f64;
    let top = if diagram.title.is_some() { 52.0 } else { 22.0 };
    let row_step = 48.0f64;

    let mut roots: Vec<usize> = Vec::new();
    let mut has_parent = vec![false; nodes.len()];
    for node in &nodes {
        for &c in &node.children {
            has_parent[c] = true;
        }
    }
    for (idx, p) in has_parent.iter().enumerate() {
        if !p {
            roots.push(idx);
        }
    }

    fn layout_subtree(
        idx: usize,
        nodes: &mut [MindNode],
        next_y: &mut f64,
        col_step: f64,
        row_step: f64,
    ) -> f64 {
        let children = nodes[idx].children.clone();
        nodes[idx].x = 24.0 + nodes[idx].depth as f64 * col_step + 68.0;
        if children.is_empty() {
            let y = *next_y;
            *next_y += row_step;
            nodes[idx].y = y;
            y
        } else {
            let mut sum = 0.0;
            for &c in &children {
                sum += layout_subtree(c, nodes, next_y, col_step, row_step);
            }
            let y = sum / children.len() as f64;
            nodes[idx].y = y;
            y
        }
    }

    let mut next_y = top + 24.0;
    for r in roots {
        layout_subtree(r, &mut nodes, &mut next_y, col_step, row_step);
    }

    let width = (48.0 + (max_depth + 1) as f64 * col_step).max(380.0) as f32;
    let height = (next_y + 18.0).max(200.0) as f32;

    let mut svg = start_diagram_svg(width, height, diagram.title.as_deref(), theme);
    for idx in 0..nodes.len() {
        let px = nodes[idx].x + box_w * 0.5;
        let py = nodes[idx].y;
        let color = xml_esc(theme.series_color(nodes[idx].depth));
        for &c in &nodes[idx].children {
            let cx = nodes[c].x - box_w * 0.5;
            let cy = nodes[c].y;
            let mx = (px + cx) * 0.5;
            let _ = writeln!(
                svg,
                "  <path d=\"M {px:.1} {py:.1} C {mx:.1} {py:.1}, {mx:.1} {cy:.1}, {cx:.1} {cy:.1}\" fill=\"none\" stroke=\"{color}\" stroke-width=\"1.8\"/>"
            );
        }
    }

    for n in &nodes {
        let color = xml_esc(theme.series_color(n.depth));
        let _ = writeln!(
            svg,
            "  <rect x=\"{:.1}\" y=\"{:.1}\" width=\"{box_w:.1}\" height=\"{box_h:.1}\" rx=\"17\" fill=\"{}\" stroke=\"{color}\" stroke-width=\"1.6\"/>",
            n.x - box_w * 0.5,
            n.y - box_h * 0.5,
            xml_esc(&theme.bg)
        );
        let _ = writeln!(
            svg,
            "  <text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-size=\"12\" font-weight=\"500\" fill=\"{}\">{}</text>",
            n.x,
            n.y + 4.0,
            xml_esc(&theme.text),
            xml_esc(&truncate_words(&n.label, 18))
        );
    }

    svg.push_str("</svg>\n");
    Ok(RenderedVisual { svg, width, height })
}

fn start_diagram_svg(width: f32, height: f32, title: Option<&str>, theme: &RenderTheme) -> String {
    let mut svg = String::with_capacity(2048);
    let _ = writeln!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\" font-family=\"{}\">",
        xml_esc(&theme.font_family)
    );
    let _ = writeln!(
        svg,
        "  <rect x=\"0\" y=\"0\" width=\"{width}\" height=\"{height}\" rx=\"8\" fill=\"{}\" stroke=\"{}\" stroke-width=\"1\"/>",
        xml_esc(&theme.surface),
        xml_esc(&theme.grid)
    );
    if let Some(t) = title {
        let _ = writeln!(
            svg,
            "  <text x=\"{}\" y=\"28\" text-anchor=\"middle\" font-size=\"15\" font-weight=\"600\" fill=\"{}\">{}</text>",
            width * 0.5,
            xml_esc(&theme.text),
            xml_esc(t)
        );
    }
    svg
}
