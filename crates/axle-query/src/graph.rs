use std::fmt::Write as _;

use axle_repository::{PackageKind, Workspace};
use axle_task_graph::{Plan, TaskKind};
use serde::Serialize;

const NODE_HEIGHT: u32 = 32;
const ROW: u32 = 48;
const COLUMN_GAP: u32 = 96;
const MARGIN: u32 = 24;
const CHARACTER: u32 = 7;
const PADDING: u32 = 24;
const NARROWEST: u32 = 80;
const SWEEPS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum NodeKind {
    Package,
    Project,
    Task,
    PersistentTask,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Node {
    pub id: String,
    pub package: String,
    pub kind: NodeKind,
    pub affected: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Graph {
    pub nodes: Vec<Node>,
    pub edges: Vec<(usize, usize)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Placed {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub layer: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Layout {
    pub nodes: Vec<Placed>,
    pub width: u32,
    pub height: u32,
}

impl Graph {
    #[must_use]
    pub fn of_tasks(plan: &Plan, affected: &dyn Fn(&str) -> bool) -> Self {
        Self {
            nodes: plan
                .tasks
                .iter()
                .map(|task| {
                    let id = task.id.to_string();
                    Node {
                        affected: affected(&id),
                        id,
                        package: task.id.package.clone(),
                        kind: if task.kind == TaskKind::LongRunning {
                            NodeKind::PersistentTask
                        } else {
                            NodeKind::Task
                        },
                    }
                })
                .collect(),
            edges: plan
                .tasks
                .iter()
                .enumerate()
                .flat_map(|(place, task)| task.waits_for.iter().map(move |before| (*before, place)))
                .collect(),
        }
    }

    #[must_use]
    pub fn of_projects(
        workspace: &Workspace,
        chosen: &[bool],
        affected: &dyn Fn(&str) -> bool,
    ) -> Self {
        let mut places = vec![None; workspace.packages.len()];
        let mut nodes = Vec::new();
        for (position, package) in workspace.packages.iter().enumerate() {
            if chosen.get(position).copied().unwrap_or(false) {
                places[position] = Some(nodes.len());
                nodes.push(Node {
                    id: package.name.clone(),
                    package: package.name.clone(),
                    kind: match package.kind {
                        PackageKind::Package => NodeKind::Package,
                        PackageKind::Project | PackageKind::Plugin => NodeKind::Project,
                    },
                    affected: affected(&package.name),
                });
            }
        }
        let edges = workspace
            .dependencies()
            .iter()
            .enumerate()
            .filter_map(|(position, uses)| Some((places[position]?, uses)))
            .flat_map(|(dependent, uses)| {
                uses.iter()
                    .filter_map(|used| places[*used])
                    .map(move |used| (used, dependent))
                    .collect::<Vec<_>>()
            })
            .collect();
        Self { nodes, edges }
    }

    #[must_use]
    pub fn before(&self, node: usize) -> Vec<usize> {
        self.edges
            .iter()
            .filter(|(_, after)| *after == node)
            .map(|(before, _)| *before)
            .collect()
    }
}

#[must_use]
pub fn layout(graph: &Graph) -> Layout {
    let count = graph.nodes.len();
    let mut before = vec![Vec::new(); count];
    let mut after = vec![Vec::new(); count];
    for &(from, to) in &graph.edges {
        if from < count && to < count && from != to {
            before[to].push(from);
            after[from].push(to);
        }
    }
    let layers = layers(&before);
    let deepest = layers.iter().copied().max().map_or(0, |layer| layer + 1);
    let mut rows: Vec<Vec<usize>> = vec![Vec::new(); deepest];
    for (node, layer) in layers.iter().enumerate() {
        rows[*layer].push(node);
    }
    order(&mut rows, &layers, &before, &after);
    let widths: Vec<u32> = graph.nodes.iter().map(|node| width(&node.id)).collect();
    let tallest = rows.iter().map(Vec::len).max().unwrap_or(0);
    let mut placed = vec![
        Placed {
            x: 0,
            y: 0,
            width: 0,
            layer: 0
        };
        count
    ];
    let mut x = MARGIN;
    for (layer, row) in rows.iter().enumerate() {
        let column = row.iter().map(|node| widths[*node]).max().unwrap_or(0);
        let offset = to_u32(tallest - row.len()) * ROW / 2;
        for (index, node) in row.iter().enumerate() {
            placed[*node] = Placed {
                x,
                y: MARGIN + offset + to_u32(index) * ROW,
                width: widths[*node],
                layer,
            };
        }
        x += column + COLUMN_GAP;
    }
    Layout {
        nodes: placed,
        width: if rows.is_empty() {
            2 * MARGIN
        } else {
            x - COLUMN_GAP + MARGIN
        },
        height: 2 * MARGIN + to_u32(tallest.saturating_sub(1)) * ROW + NODE_HEIGHT,
    }
}

fn to_u32(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

fn width(label: &str) -> u32 {
    (to_u32(label.chars().count()) * CHARACTER + PADDING).max(NARROWEST)
}

fn layers(before: &[Vec<usize>]) -> Vec<usize> {
    let count = before.len();
    let mut layer: Vec<Option<usize>> = vec![None; count];
    let mut open = vec![false; count];
    for start in 0..count {
        if layer[start].is_some() {
            continue;
        }
        let mut stack = vec![(start, 0)];
        open[start] = true;
        while let Some((node, next)) = stack.pop() {
            if let Some(&dependency) = before[node].get(next) {
                stack.push((node, next + 1));
                if layer[dependency].is_none() && !open[dependency] {
                    open[dependency] = true;
                    stack.push((dependency, 0));
                }
            } else {
                open[node] = false;
                layer[node] = Some(
                    before[node]
                        .iter()
                        .filter_map(|dependency| layer[*dependency])
                        .max()
                        .map_or(0, |deepest| deepest + 1),
                );
            }
        }
    }
    layer.into_iter().map(Option::unwrap_or_default).collect()
}

fn order(rows: &mut [Vec<usize>], layers: &[usize], before: &[Vec<usize>], after: &[Vec<usize>]) {
    let mut position = vec![0.0_f64; layers.len()];
    for row in rows.iter() {
        for (index, node) in row.iter().enumerate() {
            position[*node] = f64::from(to_u32(index));
        }
    }
    for sweep in 0..SWEEPS {
        let downwards = sweep % 2 == 0;
        let neighbours = if downwards { before } else { after };
        let range: Vec<usize> = if downwards {
            (1..rows.len()).collect()
        } else {
            (0..rows.len().saturating_sub(1)).rev().collect()
        };
        for layer in range {
            let centre = |node: usize| {
                let near: Vec<f64> = neighbours[node]
                    .iter()
                    .filter(|other| layers[**other] != layer)
                    .map(|other| position[*other])
                    .collect();
                if near.is_empty() {
                    position[node]
                } else {
                    near.iter().sum::<f64>() / f64::from(to_u32(near.len()))
                }
            };
            let mut keyed: Vec<(f64, usize)> = rows[layer]
                .iter()
                .map(|node| (centre(*node), *node))
                .collect();
            keyed.sort_by(|left, right| left.0.total_cmp(&right.0).then(left.1.cmp(&right.1)));
            rows[layer] = keyed.into_iter().map(|(_, node)| node).collect();
            for (index, node) in rows[layer].iter().enumerate() {
                position[*node] = f64::from(to_u32(index));
            }
        }
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

#[must_use]
pub fn svg(graph: &Graph, layout: &Layout) -> String {
    let mut out = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {height}" width="{width}" height="{height}" font-family="ui-sans-serif, system-ui, sans-serif" font-size="12">
<style>.edge{{fill:none;stroke:#94a3b8;stroke-width:1.5}}.node rect{{fill:#f8fafc;stroke:#64748b;stroke-width:1}}.node.affected rect{{fill:#fef3c7;stroke:#d97706;stroke-width:2}}.node text{{fill:#0f172a}}</style>
<defs><marker id="arrow" viewBox="0 0 8 8" refX="8" refY="4" markerWidth="8" markerHeight="8" orient="auto"><path d="M0,0L8,4L0,8z" fill="#94a3b8"/></marker></defs>
"##,
        width = layout.width,
        height = layout.height
    );
    for &(from, to) in &graph.edges {
        let (Some(start), Some(end)) = (layout.nodes.get(from), layout.nodes.get(to)) else {
            continue;
        };
        let (x1, y1) = (start.x + start.width, start.y + NODE_HEIGHT / 2);
        let (x2, y2) = (end.x, end.y + NODE_HEIGHT / 2);
        let bend = (x2.saturating_sub(x1)) / 2;
        let _ = writeln!(
            out,
            r#"<path class="edge" d="M{x1},{y1} C{},{y1} {},{y2} {x2},{y2}" marker-end="url(#arrow)"/>"#,
            x1 + bend,
            x2.saturating_sub(bend)
        );
    }
    for (node, placed) in graph.nodes.iter().zip(&layout.nodes) {
        let class = if node.affected {
            "node affected"
        } else {
            "node"
        };
        let label = escape(&node.id);
        let _ = writeln!(
            out,
            r#"<g class="{class}"><title>{label}</title><rect x="{}" y="{}" width="{}" height="{NODE_HEIGHT}" rx="6"/><text x="{}" y="{}" dominant-baseline="middle">{label}</text></g>"#,
            placed.x,
            placed.y,
            placed.width,
            placed.x + PADDING / 2,
            placed.y + NODE_HEIGHT / 2
        );
    }
    out.push_str("</svg>\n");
    out
}
