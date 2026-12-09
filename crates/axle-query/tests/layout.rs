use std::time::{Duration, Instant};

use axle_query::{Graph, Layout, Node, NodeKind, layout};
use axle_test_utils::fastest;

fn graph(count: usize, edges: &[(usize, usize)]) -> Graph {
    Graph {
        nodes: (0..count)
            .map(|index| Node {
                id: format!("@acme/package-{index}"),
                package: format!("@acme/package-{index}"),
                kind: NodeKind::Package,
                affected: false,
            })
            .collect(),
        edges: edges.to_vec(),
    }
}

fn overlaps(layout: &Layout) -> bool {
    let placed = &layout.nodes;
    placed.iter().enumerate().any(|(index, one)| {
        placed[index + 1..].iter().any(|other| {
            one.x < other.x + other.width
                && other.x < one.x + one.width
                && one.y < other.y + 32
                && other.y < one.y + 32
        })
    })
}

fn large(count: usize) -> Graph {
    let edges: Vec<(usize, usize)> = (1..count)
        .flat_map(|index| {
            [index / 2, index / 3, index.saturating_sub(7)]
                .into_iter()
                .filter(move |dependency| *dependency < index)
                .map(move |dependency| (dependency, index))
        })
        .collect();
    graph(count, &edges)
}

#[test]
fn places_dependencies_in_earlier_layers_without_overlaps() {
    let diamond = graph(5, &[(0, 1), (0, 2), (1, 3), (2, 3), (0, 3)]);
    let placed = layout(&diamond);
    assert_eq!(
        placed
            .nodes
            .iter()
            .map(|node| node.layer)
            .collect::<Vec<_>>(),
        [0, 1, 1, 2, 0]
    );
    assert!(!overlaps(&placed));
    for (from, to) in &diamond.edges {
        assert!(placed.nodes[*from].x + placed.nodes[*from].width < placed.nodes[*to].x);
    }
    assert!(
        placed
            .nodes
            .iter()
            .all(|node| node.x + node.width <= placed.width && node.y + 32 <= placed.height)
    );
}

#[test]
fn lays_out_a_circle_and_an_empty_graph() {
    let circle = layout(&graph(3, &[(0, 1), (1, 2), (2, 0)]));
    assert!(!overlaps(&circle));
    let layers: Vec<usize> = circle.nodes.iter().map(|node| node.layer).collect();
    assert_eq!(
        layers.iter().filter(|layer| **layer == 0).count(),
        1,
        "{layers:?}"
    );
    let empty = layout(&graph(0, &[]));
    assert_eq!(empty.nodes, []);
    assert!(empty.width > 0 && empty.height > 0);
}

#[test]
fn reduces_crossings_between_layers() {
    let crossed = graph(4, &[(0, 3), (1, 2)]);
    let placed = layout(&crossed);
    let above = |one: usize, other: usize| placed.nodes[one].y < placed.nodes[other].y;
    assert_eq!(above(0, 1), above(3, 2));
}

#[test]
fn every_edge_of_a_large_graph_points_forwards() {
    let large = large(1000);
    let placed = layout(&large);
    assert!(!overlaps(&placed));
    for (from, to) in &large.edges {
        assert!(placed.nodes[*from].layer < placed.nodes[*to].layer);
    }
}

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "timing is only meaningful in a release build"
)]
fn lays_out_1000_packages_in_under_50_ms() {
    let large = large(1000);
    let time = fastest(5, || {
        let started = Instant::now();
        let placed = layout(&large);
        let elapsed = started.elapsed();
        assert_eq!(placed.nodes.len(), 1000);
        elapsed
    });
    assert!(time < Duration::from_millis(50), "took {time:?}");
}
