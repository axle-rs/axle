use std::fmt;

use axle_globwalk::Matcher;
use axle_paths::RelativePath;
use axle_repository::Workspace;

use crate::selection::{Selection, Test, test_patterns};
use crate::{Plan, Task};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shard {
    pub index: usize,
    pub count: usize,
}

impl Shard {
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let (index, count) = text.split_once('/')?;
        let (index, count): (usize, usize) =
            (index.trim().parse().ok()?, count.trim().parse().ok()?);
        (1..=count)
            .contains(&index)
            .then_some(Self { index, count })
    }

    fn owns(self, position: usize) -> bool {
        position % self.count == self.index - 1
    }

    fn share(self, mut files: Vec<(RelativePath, u64)>) -> Vec<RelativePath> {
        files.sort_by(|left, right| right.1.cmp(&left.1).then_with(|| left.0.cmp(&right.0)));
        let mut loads = vec![0_u64; self.count];
        let mut mine = Vec::new();
        for (file, size) in files {
            let lightest = (0..self.count)
                .min_by_key(|shard| (loads[*shard], *shard))
                .unwrap_or_default();
            loads[lightest] += size.max(1);
            if lightest == self.index - 1 {
                mine.push(file);
            }
        }
        mine.sort();
        mine
    }
}

impl fmt::Display for Shard {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.index, self.count)
    }
}

pub(crate) fn split(
    shard: Shard,
    workspace: &Workspace,
    folder: &RelativePath,
    config: &axle_config::Task,
    selection: Option<&Selection>,
) -> Selection {
    let chosen = if let Some(Selection::Files { tests, .. }) = selection {
        Some(tests)
    } else {
        None
    };
    let files: Vec<(RelativePath, u64)> = if let Some(tests) = chosen {
        tests
            .iter()
            .map(|test| {
                let size = std::fs::metadata(workspace.root.join(test.file.as_str()))
                    .map_or(0, |metadata| metadata.len());
                (test.file.clone(), size)
            })
            .collect()
    } else {
        let matcher = Matcher::new(test_patterns(config)).unwrap_or_default();
        axle_globwalk::files(&workspace.root, folder, &matcher)
    };
    let reached = |file: &RelativePath| {
        chosen
            .and_then(|tests| tests.iter().find(|test| &test.file == file))
            .map_or_else(Vec::new, |test| test.reaches.clone())
    };
    let tests = shard
        .share(files)
        .into_iter()
        .map(|file| Test {
            reaches: reached(&file),
            file,
        })
        .collect();
    Selection::Files {
        changed: Vec::new(),
        tests,
        deleted: Vec::new(),
    }
}

fn was_split(task: &Task) -> bool {
    task.requested
        && task.config.split.as_ref().is_some_and(|found| found.value)
        && matches!(task.selection, Some(Selection::Files { .. }))
}

fn empty(task: &Task) -> bool {
    matches!(&task.selection, Some(Selection::Files { tests, .. }) if tests.is_empty())
}

pub(crate) fn keep(plan: Plan, shard: Shard) -> Plan {
    let mut alone: Vec<usize> = (0..plan.tasks.len())
        .filter(|place| plan.tasks[*place].requested && !was_split(&plan.tasks[*place]))
        .collect();
    alone.sort_by_key(|place| plan.tasks[*place].id.to_string());
    let mut kept = vec![false; plan.tasks.len()];
    let mut stack: Vec<usize> = alone
        .iter()
        .enumerate()
        .filter(|(position, _)| shard.owns(*position))
        .map(|(_, place)| *place)
        .collect();
    stack.extend((0..plan.tasks.len()).filter(|place| {
        let task = &plan.tasks[*place];
        was_split(task) && !empty(task)
    }));
    while let Some(place) = stack.pop() {
        let task = &plan.tasks[place];
        if was_split(task) && empty(task) {
            continue;
        }
        if !std::mem::replace(&mut kept[place], true) {
            stack.extend(task.waits_for.iter().chain(&task.with));
        }
    }
    plan.keep(&kept)
}

#[cfg(test)]
mod tests {
    use axle_paths::RelativePath;

    use super::Shard;

    fn file(name: &str, size: u64) -> (RelativePath, u64) {
        (RelativePath::new(std::path::Path::new(name)), size)
    }

    #[test]
    fn reads_a_shard_and_refuses_one_out_of_range() {
        assert_eq!(Shard::parse("2/4"), Some(Shard { index: 2, count: 4 }));
        for wrong in ["0/4", "5/4", "1/0", "2", "a/b", "-1/2"] {
            assert_eq!(Shard::parse(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn shares_files_by_size_so_every_file_lands_in_exactly_one_shard() {
        let files = vec![
            file("a.test.ts", 900),
            file("b.test.ts", 100),
            file("c.test.ts", 500),
            file("d.test.ts", 400),
            file("e.test.ts", 0),
        ];
        let shares: Vec<Vec<RelativePath>> = (1..=2)
            .map(|index| Shard { index, count: 2 }.share(files.clone()))
            .collect();
        let names = |share: &[RelativePath]| -> Vec<String> {
            share.iter().map(ToString::to_string).collect()
        };
        assert_eq!(names(&shares[0]), ["a.test.ts", "b.test.ts"]);
        assert_eq!(names(&shares[1]), ["c.test.ts", "d.test.ts", "e.test.ts"]);
    }
}
